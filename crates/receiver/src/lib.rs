pub mod delivery;
pub mod desktop;
pub mod pairing;
use anyhow::{Context, Result, ensure};
use delivery::{Delivery, MirrorBody};
use fs2::FileExt;
use openssl::ssl::SslAcceptor;
use pairing::{Challenge, Grant, Identity};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader, IsTerminal, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Clone)]
pub struct Phone {
    pub id: String,
    pub origin: String,
    pub fingerprint: String,
    pub reading: bool,
}

impl Phone {
    fn paired(grant: &Grant) -> Self {
        Self {
            // Re-pairing invalidates pending UI actions even for the same certificate.
            id: Uuid::new_v4().to_string(),
            origin: grant.origin.clone(),
            fingerprint: grant.pin.clone(),
            reading: false,
        }
    }
}

type Phones = Arc<Mutex<Vec<Phone>>>;

pub struct Receiver {
    acceptor: SslAcceptor,
    identity: Identity,
    account: Option<String>,
    library: String,
    challenge: Option<Challenge>,
    phones: Phones,
    delivery: Delivery,
}
impl Receiver {
    pub fn new(
        path: &Path,
        identity: Identity,
        account: Option<String>,
        pair: bool,
    ) -> Result<Self> {
        let store = kernel::Library::open(path)?;
        let library = store.id()?;
        let phones = identity
            .grants
            .iter()
            .filter(|g| g.allows(&g.origin, &g.pin, &library))
            .map(Phone::paired)
            .collect();
        Ok(Self {
            acceptor: identity.acceptor()?,
            identity,
            account,
            library,
            challenge: pair.then(|| Challenge::new(Instant::now())),
            phones: Arc::new(Mutex::new(phones)),
            delivery: Delivery::new(store, path.to_owned())?,
        })
    }
    /// Allow mirror reads from an existing pairing for this receiver instance only.
    pub fn enable_mirror(&mut self, origin: &str) -> Result<()> {
        let mut phones = self.phones.lock().unwrap();
        let index = phones
            .iter()
            .position(|p| p.origin == origin)
            .context("mirror requires an active pairing for this library")?;
        for (i, phone) in phones.iter_mut().enumerate() {
            phone.reading = i == index;
        }
        Ok(())
    }

    pub fn disable_mirror(&mut self) {
        for phone in self.phones.lock().unwrap().iter_mut() {
            phone.reading = false;
        }
    }
    pub fn enrollment(&self, endpoint: &str) -> Option<String> {
        self.challenge.as_ref().map(|challenge| {
            json!({
                "endpoint": endpoint,
                "library_id": self.library,
                "token": challenge.token,
                "pin": self.identity.pin(),
                "certificate": self.identity.certificate(),
            })
            .to_string()
        })
    }
    pub fn handle(
        &mut self,
        socket: TcpStream,
        confirm: impl FnOnce(&str, &str) -> bool,
    ) -> Result<()> {
        self.respond(socket, confirm).map(|_| ())
    }

    fn respond(
        &mut self,
        socket: TcpStream,
        confirm: impl FnOnce(&str, &str) -> bool,
    ) -> Result<u16> {
        socket.set_read_timeout(Some(Duration::from_secs(15)))?;
        socket.set_write_timeout(Some(Duration::from_secs(15)))?;
        let mut stream = self.acceptor.accept(socket)?;
        let cert = stream
            .ssl()
            .peer_certificate()
            .context("missing client identity")?;
        let pin = hex::encode(cert.digest(openssl::hash::MessageDigest::sha256())?);
        let mut input = BufReader::new(&mut stream);
        let mut header = Vec::new();
        while !header.ends_with(b"\r\n\r\n") {
            let cap = 16384 - header.len();
            ensure!(
                input
                    .by_ref()
                    .take(cap as u64)
                    .read_until(b'\n', &mut header)?
                    > 0,
                "invalid headers"
            );
        }
        let mut headers = [httparse::EMPTY_HEADER; 48];
        let mut req = httparse::Request::new(&mut headers);
        ensure!(req.parse(&header)?.is_complete(), "incomplete header");
        let mut length = None;
        let mut library = None;
        for h in req.headers.iter() {
            if h.name.eq_ignore_ascii_case("content-length") {
                ensure!(length.is_none(), "duplicate length");
                length = Some(std::str::from_utf8(h.value)?.parse::<u64>()?);
            }
            if h.name.eq_ignore_ascii_case("x-library-id") {
                ensure!(library.is_none(), "duplicate destination");
                library = Some(std::str::from_utf8(h.value)?);
            }
            ensure!(
                !h.name.eq_ignore_ascii_case("transfer-encoding"),
                "fixed length required"
            );
        }
        let method = req.method.unwrap();
        let path = req.path.unwrap();
        let mirror = path == "/v1/mirror" || path.starts_with("/v1/mirror/assets/");
        let response = if mirror {
            let allowed = library == Some(self.library.as_str())
                && self.phones.lock().unwrap().iter().any(|phone| {
                    phone.reading
                        && phone.fingerprint == pin
                        && self
                            .identity
                            .grants
                            .iter()
                            .any(|active| active.allows(&phone.origin, &pin, &self.library))
                });
            if allowed {
                self.delivery
                    .mirror(method, path, length, &mut input.take(length.unwrap_or(0)))
            } else {
                Err(403)
            }
        } else if length.is_none() && !path.ends_with("/commit") {
            Err(411)
        } else {
            let len = length.unwrap_or(0);
            let mut body = input.take(len);
            let response = if path == "/v1/pair" && method == "POST" {
                if len > 4096 {
                    Err(413)
                } else {
                    let mut buf = vec![];
                    body.read_to_end(&mut buf)?;
                    ensure!(buf.len() as u64 == len, "truncated request");
                    self.enroll(&buf, &pin, confirm)
                }
            } else if let Some(grant) = self.identity.grants.iter().find(|g| {
                g.allows(&g.origin, &pin, library.unwrap_or_default()) && g.library == self.library
            }) {
                self.delivery
                    .request(&grant.origin, method, path, Some(len), &mut body)
            } else {
                Err(403)
            };
            match response {
                Ok(value) => Ok(MirrorBody::Json(serde_json::to_vec(&value)?)),
                Err(status) => Err(status),
            }
        };
        let (status, body) = match response {
            Ok(body) => (200, body),
            Err(status) => (
                status,
                MirrorBody::Json(serde_json::to_vec(&json!({"status":status}))?),
            ),
        };
        let (content_type, len) = match &body {
            MirrorBody::Json(bytes) => ("application/json", bytes.len() as u64),
            MirrorBody::Asset(_, len) => ("application/octet-stream", *len),
        };
        write!(
            stream,
            "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n",
            if status == 200 { "OK" } else { "Rejected" },
        )?;
        match body {
            MirrorBody::Json(bytes) => stream.write_all(&bytes)?,
            MirrorBody::Asset(file, len) => {
                ensure!(
                    io::copy(&mut file.take(len), &mut stream)? == len,
                    "truncated asset"
                );
            }
        }
        stream.flush()?;
        let _ = stream.shutdown();
        if status != 200 && length.unwrap_or_default() > 0 {
            // Early rejection can leave a TLS record in flight. Closing with unread
            // TCP data resets the connection before the client sees the rejection.
            let mut socket = stream.get_ref();
            let _ = socket.shutdown(std::net::Shutdown::Write);
            if socket
                .set_read_timeout(Some(Duration::from_millis(100)))
                .is_ok()
            {
                let _ = socket.read(&mut [0; 32 * 1024]);
            }
        }
        Ok(status)
    }
    fn enroll(
        &mut self,
        buf: &[u8],
        pin: &str,
        confirm: impl FnOnce(&str, &str) -> bool,
    ) -> Result<Value, u16> {
        #[derive(serde::Deserialize)]
        struct Request {
            origin_device: String,
            library_id: String,
            token: String,
        }
        let request: Request = serde_json::from_slice(buf).map_err(|_| 400u16)?;
        let origin = request.origin_device;
        if request.library_id != self.library
            || !Uuid::parse_str(&origin)
                .is_ok_and(|u| u.get_version_num() == 7 && u.to_string() == origin)
            || !self
                .challenge
                .as_mut()
                .is_some_and(|c| c.take(&request.token, Instant::now()))
            || !confirm(&origin, pin)
        {
            return Err(403);
        }
        let old = self.identity.grants.clone();
        self.identity
            .grants
            .retain(|g| g.origin != origin && g.pin != pin);
        self.identity.grants.push(Grant {
            origin: origin.clone(),
            pin: pin.into(),
            library: self.library.clone(),
            revoked: false,
        });
        if let Some(account) = &self.account
            && self.identity.save(account).is_err()
        {
            self.identity.grants = old;
            return Err(503);
        }
        // Even re-enrollment with the same leaf replaces the pairing.
        let mut phones = self.phones.lock().unwrap();
        phones.retain(|p| p.origin != origin && p.fingerprint != pin);
        phones.push(Phone::paired(self.identity.grants.last().unwrap()));
        Ok(json!({"library_id":self.library,"origin_device":origin}))
    }
}
fn address() -> Result<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.connect("192.0.2.1:9")?;
    match socket.local_addr()?.ip() {
        std::net::IpAddr::V4(ip) => Ok(ip),
        _ => anyhow::bail!("use --address with a LAN IPv4 address"),
    }
}

fn persistent_account(path: &Path, library: &str) -> Result<(std::fs::File, String)> {
    use std::fs::{File, OpenOptions};
    use std::os::unix::fs::OpenOptionsExt;
    let marker = path.join(".receiver");
    let mut lock: File = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(marker)?;
    lock.try_lock_exclusive()
        .context("stop the running receiver first")?;
    let mut instance = String::new();
    lock.read_to_string(&mut instance)?;
    if instance.is_empty() {
        instance = Uuid::new_v4().to_string();
        lock.write_all(instance.as_bytes())?;
        lock.sync_all()?;
    }
    let account = format!("{library}:{}", Uuid::parse_str(&instance)?);
    Ok((lock, account))
}

fn register(daemon: &mdns_sd::ServiceDaemon, library: &str, ip: Ipv4Addr, port: u16) -> Result<()> {
    let name = format!("Sira-{}", &library[..8]);
    let properties = [("library_id", library)];
    let service = mdns_sd::ServiceInfo::new(
        "_learning._tcp.local.",
        &name,
        &format!("{name}.local."),
        std::net::IpAddr::V4(ip),
        port,
        &properties[..],
    )?;
    daemon.register(service)?;
    Ok(())
}

pub fn run(
    path: &Path,
    pair: bool,
    revoke: Option<String>,
    bind: Option<Ipv4Addr>,
    port: u16,
    mirror: Option<&str>,
) -> Result<()> {
    let library = kernel::Library::open(path)?.id()?;
    let (_lock, account) = persistent_account(path, &library)?;
    let mut identity = Identity::load(&account)?;
    if let Some(origin) = revoke {
        identity.revoke(&origin)?;
        return identity.save(&account);
    }
    ensure!(
        !pair || (io::stdin().is_terminal() && io::stdout().is_terminal()),
        "pair from an interactive terminal"
    );
    let ip = match bind {
        Some(ip) => ip,
        None => address()?,
    };
    ensure!(!ip.is_unspecified(), "bind a specific interface");
    let mut receiver = Receiver::new(path, identity, Some(account), pair)?;
    if let Some(origin) = mirror {
        receiver.enable_mirror(origin)?;
    }
    let listener = TcpListener::bind((ip, port))?;
    let endpoint = format!("https://{}", listener.local_addr()?);
    let server = mdns_sd::ServiceDaemon::new();
    if let Ok(d) = &server
        && register(d, &library, ip, listener.local_addr()?.port()).is_err()
    {
        eprintln!("Bonjour unavailable; use the manual address.")
    }
    eprintln!("Receiving at {endpoint} · Ctrl-C to stop");
    if let Some(text) = receiver.enrollment(&endpoint) {
        let code = qrcode::QrCode::new(text.as_bytes())?;
        println!(
            "{}\n{text}\nEnrollment expires in five minutes. Do not share it.",
            code.render::<qrcode::render::unicode::Dense1x2>()
                .dark_color(qrcode::render::unicode::Dense1x2::Light)
                .light_color(qrcode::render::unicode::Dense1x2::Dark)
                .build()
        );
    }
    for stream in listener.incoming() {
        if receiver
            .handle(stream?, |origin, pin| {
                eprintln!(
                    "Phone {origin}\nCertificate {pin}\nType yes to allow uploads from this phone:"
                );
                let mut answer = String::new();
                io::stdin().read_line(&mut answer).is_ok() && answer.trim() == "yes"
            })
            .is_err()
        {
            eprintln!("Connection interrupted or TLS request rejected.");
        }
    }
    Ok(())
}
