use crate::{Receiver, address, pairing::Identity, persistent_account, register};
use anyhow::{Context, Result, ensure};
use std::{
    io::ErrorKind,
    net::{Shutdown, TcpListener, TcpStream},
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct PairingRequest {
    pub origin: String,
    pub fingerprint: String,
}

#[derive(Clone)]
pub struct Status {
    pub running: bool,
    pub endpoint: String,
    pub enrollment: Option<String>,
    pub request: Option<PairingRequest>,
    pub message: Option<String>,
    pub error: Option<String>,
}

struct State {
    status: Status,
    enrollment_deadline: Instant,
    active: Option<TcpStream>,
    decision: Option<mpsc::Sender<bool>>,
}

type Shared = Arc<Mutex<State>>;

/// A capture-only listener. Dropping the handle stops it and releases the library lock.
pub struct DesktopReceiver {
    state: Shared,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl DesktopReceiver {
    pub fn start(root: &Path) -> Result<Self> {
        let ip = address().context("could not find a LAN IPv4 address")?;
        ensure!(
            !ip.is_unspecified() && !ip.is_loopback(),
            "connect this Mac to the local network first"
        );
        let listener = TcpListener::bind((ip, 0)).context("could not bind the capture receiver")?;
        let library = kernel::Library::open(root)?.id()?;
        let (lock, account) = persistent_account(root, &library)?;
        let identity = Identity::load(&account)
            .context("could not load the receiver identity from Keychain")?;
        let receiver = Receiver::new(root, identity, Some(account), true)?;
        let deadline = receiver.challenge.as_ref().unwrap().deadline();
        let daemon = mdns_sd::ServiceDaemon::new().ok();
        Self::spawn(listener, receiver, daemon, deadline, lock)
    }

    fn spawn(
        listener: TcpListener,
        mut receiver: Receiver,
        daemon: Option<mdns_sd::ServiceDaemon>,
        deadline: Instant,
        lock: std::fs::File,
    ) -> Result<Self> {
        listener.set_nonblocking(true)?;
        let local = listener.local_addr()?;
        let endpoint = format!("https://{local}");
        let advertised = daemon.as_ref().is_some_and(|daemon| match local.ip() {
            std::net::IpAddr::V4(ip) => {
                register(daemon, &receiver.library, ip, local.port()).is_ok()
            }
            _ => false,
        });
        let state = Arc::new(Mutex::new(State {
            status: Status {
                running: true,
                enrollment: receiver.enrollment(&endpoint),
                endpoint,
                request: None,
                message: (!advertised)
                    .then(|| "Bonjour unavailable; use the displayed address to connect.".into()),
                error: None,
            },
            enrollment_deadline: deadline,
            active: None,
            decision: None,
        }));
        let shared = Arc::clone(&state);
        let worker = thread::Builder::new()
            .name("sira-receiver".into())
            .spawn(move || {
                let result = receive(&listener, &mut receiver, &shared);
                drop(listener);
                if let Some(daemon) = daemon {
                    let _ = daemon.shutdown();
                }
                drop(lock);
                let mut state = shared.lock().unwrap();
                state.status.running = false;
                state.status.enrollment = None;
                state.status.request = None;
                if let Err(error) = result {
                    state.status.error = Some(format!("Receiver stopped: {error:#}"));
                }
            })?;
        Ok(Self {
            state,
            worker: Mutex::new(Some(worker)),
        })
    }

    pub fn status(&self) -> Status {
        let mut state = self.state.lock().unwrap();
        if Instant::now() >= state.enrollment_deadline && state.status.enrollment.take().is_some() {
            state.status.message =
                Some("Pairing code expired. Restart receiving to show a new code.".into());
        }
        state.status.clone()
    }

    pub fn decide(&self, origin: &str, approve: bool) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        ensure!(
            state
                .status
                .request
                .as_ref()
                .is_some_and(|request| request.origin == origin),
            "this pairing request is no longer pending"
        );
        let decision = state
            .decision
            .take()
            .context("this pairing request is no longer pending")?;
        state.status.request = None;
        decision
            .send(approve)
            .context("this pairing request timed out")
    }

    pub fn stop(&self) {
        {
            let mut state = self.state.lock().unwrap();
            state.status.running = false;
            state.status.enrollment = None;
            state.status.request = None;
            state.decision = None;
            if let Some(socket) = state.active.take() {
                let _ = socket.shutdown(Shutdown::Both);
            }
        }
        if let Some(worker) = self.worker.lock().unwrap().take() {
            let _ = worker.join();
        }
    }
}

impl Drop for DesktopReceiver {
    fn drop(&mut self) {
        self.stop();
    }
}

fn receive(listener: &TcpListener, receiver: &mut Receiver, shared: &Shared) -> Result<()> {
    while shared.lock().unwrap().status.running {
        let socket = match listener.accept() {
            Ok((socket, _)) => socket,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
                continue;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        socket.set_nonblocking(false)?;
        {
            let mut state = shared.lock().unwrap();
            if !state.status.running {
                break;
            }
            state.active = Some(socket.try_clone()?);
        }
        let mut decision = None;
        let result = receiver.respond(socket, |origin, fingerprint| {
            decision = confirm(shared, origin, fingerprint);
            decision == Some(true)
        });
        let mut state = shared.lock().unwrap();
        state.active = None;
        if !state.status.running {
            break;
        }
        match (decision, result) {
            (Some(true), Ok(200)) => {
                state.status.message = Some("Phone approved for uploads.".into())
            }
            (Some(true), Ok(503)) => {
                state.status.error = Some("Could not save the pairing to Keychain.".into())
            }
            (Some(true), _) => {
                state.status.error = Some("Could not confirm pairing with the phone.".into())
            }
            (Some(false), _) => {
                state.status.message =
                    Some("Pairing declined. Restart receiving to try again.".into())
            }
            _ => {}
        }
    }
    Ok(())
}

fn confirm(shared: &Shared, origin: &str, fingerprint: &str) -> Option<bool> {
    let (send, receive) = mpsc::channel();
    {
        let mut state = shared.lock().unwrap();
        if !state.status.running {
            return None;
        }
        state.status.enrollment = None;
        state.status.request = Some(PairingRequest {
            origin: origin.into(),
            fingerprint: fingerprint.into(),
        });
        state.status.message = None;
        state.decision = Some(send);
    }
    let decision = receive.recv_timeout(Duration::from_secs(30)).ok();
    let mut state = shared.lock().unwrap();
    state.status.request = None;
    state.decision = None;
    if !state.status.running {
        return None;
    }
    if decision.is_none() {
        state.status.message =
            Some("Pairing request timed out. Restart receiving to try again.".into());
    }
    decision
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_interrupts_a_stalled_tls_handshake_and_releases_the_lock() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("library");
        let library = kernel::Library::init(&path)?.id()?;
        let (lock, _) = persistent_account(&path, &library)?;
        let receiver = Receiver::new(&path, Identity::generate()?, None, true)?;
        let deadline = receiver.challenge.as_ref().unwrap().deadline();
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let session = DesktopReceiver::spawn(listener, receiver, None, deadline, lock)?;
        let _stalled_client = TcpStream::connect(address)?;
        let accepted_by = Instant::now() + Duration::from_secs(2);
        while session.state.lock().unwrap().active.is_none() {
            ensure!(
                Instant::now() < accepted_by,
                "receiver did not accept the connection"
            );
            thread::sleep(Duration::from_millis(10));
        }
        assert!(persistent_account(&path, &library).is_err());
        let started = Instant::now();
        session.stop();
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(!session.status().running);
        assert!(TcpStream::connect(address).is_err());
        persistent_account(&path, &library)?;
        Ok(())
    }
}
