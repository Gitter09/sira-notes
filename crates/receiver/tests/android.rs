//! Run with the isolated verification APK installed; never uses personal Keychain entries.
use kernel::Library;
use receiver::{Receiver, pairing::Identity};
use std::{
    io::Write,
    net::TcpListener,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[test]
#[ignore = "requires an authorized Android device with deviceTest APKs"]
fn android_delivery() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("mac");
    let mut library = Library::init(&path)?;
    let note = library.operate(
        "create",
        serde_json::json!({
            "client_id": "android-test", "request_id": "dns-note", "kind": "note",
            "title": "DNS cache lifetime", "text": "The old address remains cached until the TTL expires."
        }),
    )?;
    for position in 1..=14 {
        library.operate("create", serde_json::json!({
            "client_id":"android-test","request_id":format!("block-{position}"),
            "kind":"block","parent_id":note["id"],"expected_version":position,
            "position":position,"style":"paragraph",
            "text":format!("Resolver step {position}: compare the expiry time with the response.")
        }))?;
    }
    let collection = library.operate("create", serde_json::json!({
        "client_id":"android-test","request_id":"networking","kind":"collection","title":"Networking"
    }))?;
    library.operate("update", serde_json::json!({
        "client_id":"android-test","request_id":"networking-member","action":"collection",
        "id":collection["id"],"expected_version":1,"op":"membership","object_id":note["id"],"enabled":true
    }))?;
    let mut server = Receiver::new(&path, Identity::generate()?, None, true)?;
    let ip = std::env::var("TEST_ADDRESS").unwrap_or_else(|_| "127.0.0.1".into());
    let port = 42978;
    let socket = TcpListener::bind((ip.as_str(), port))?;
    socket.set_nonblocking(true)?;
    let start = Instant::now();
    let endpoint = format!("https://{ip}:{port}");
    let enrollment = server.enrollment(&endpoint).unwrap();
    // A valid but unrelated trust anchor must fail the handshake before sending the real token.
    let other = Identity::generate()?;
    let mut wrong: serde_json::Value = serde_json::from_str(&enrollment)?;
    wrong["pin"] = other.pin().into();
    wrong["certificate"] = other.certificate().into();
    let mut pipe = Command::new("adb")
        .args([
            "shell",
            "-T",
            "run-as",
            "app.sira.android.verification",
            "sh",
            "-c",
            "'cat > enrollment'",
        ])
        .stdin(Stdio::piped())
        .spawn()?;
    pipe.stdin
        .take()
        .unwrap()
        .write_all(format!("{enrollment}\n{wrong}").as_bytes())?;
    assert!(pipe.wait()?.success());
    let mut child = Command::new("adb")
        .args([
            "shell",
            "am",
            "instrument",
            "-w",
            "-e",
            "class",
            "app.sira.android.TransferTest#pairedTransfer",
            "-e",
            "hardware",
            "true",
            "-e",
            "prepared",
            if std::env::var("SIRA_PREPARED_CAPTURE").as_deref() == Ok("1") {
                "true"
            } else {
                "false"
            },
            "-e",
            "offlineCheck",
            "true",
            "app.sira.android.verification.test/androidx.test.runner.AndroidJUnitRunner",
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut requests = 0;
    let mut pending = None;
    let mut processed = false;
    while child.try_wait()?.is_none() {
        if start.elapsed() > Duration::from_secs(120) {
            child.kill()?;
            anyhow::bail!("test timed out")
        }
        match socket.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false)?;
                let mut paired = None;
                match server.handle(stream, |origin, _| {
                    paired = Some(origin.to_string());
                    true
                }) {
                    Ok(()) => {
                        requests += 1;
                        if let Some(origin) = paired {
                            pending = Some(origin);
                        } else if let Some(origin) = pending.take() {
                            // The phone probes reads immediately after upload-only pairing.
                            // Grant only after that response has been sent.
                            server.enable_mirror(&origin)?;
                        }
                        if !processed && let Some(item) = library.list_inbox()?.first() {
                            library.inbox_process(
                                &item.id,
                                "An offline explanation",
                                "Reviewed on Mac",
                                None,
                                None,
                            )?;
                            processed = true;
                        }
                    }
                    Err(e) => eprintln!("test connection: {e}"),
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(e) => return Err(e.into()),
        }
    }
    let output = String::from_utf8(child.wait_with_output()?.stdout)?;
    assert!(output.contains("OK (1 test)"), "{output}");
    // Start a fresh Android process with no receiver listening.
    drop(socket);
    if std::env::var("SIRA_UPGRADE").as_deref() == Ok("1") {
        let run =
            |method: &str| -> anyhow::Result<()> {
                let output = Command::new("adb")
                .args(["shell", "am", "instrument", "-w", "-e", "class",
                    &format!("app.sira.android.TransferTest#{method}"),
                    "-e", "hardware", "true", "-e", "upgrade", "true",
                    "-e", "upgradeNote", note["id"].as_str().unwrap(),
                    "app.sira.android.verification.test/androidx.test.runner.AndroidJUnitRunner"])
                .output()?;
                let text = String::from_utf8(output.stdout)?;
                anyhow::ensure!(
                    output.status.success() && text.contains("OK (1 test)"),
                    "{text}"
                );
                println!("{method} passed");
                Ok(())
            };
        run("prepareVerificationUpgrade")?;
        let apk = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../android/app/build/outputs/apk/deviceTest/app-deviceTest.apk"
        );
        anyhow::ensure!(
            Command::new("adb")
                .args(["install", "-r", "-t", apk])
                .status()?
                .success()
        );
        run("verifyVerificationUpgrade")?;
        run("interruptedVerificationPairingMigration")?;
    }
    let roam = std::env::var("SIRA_ROAM").as_deref() == Ok("1");
    let offline = Command::new("adb")
        .args([
            "shell",
            "am",
            "instrument",
            "-w",
            "-e",
            "class",
            "app.sira.android.NavigationTest#offlineLibraryAfterTransfer",
            "-e",
            "roam",
            if roam { "true" } else { "false" },
            "-e",
            "offlineCheck",
            "true",
            "app.sira.android.verification.test/androidx.test.runner.AndroidJUnitRunner",
        ])
        .output()?;
    let output = String::from_utf8(offline.stdout)?;
    assert!(
        offline.status.success() && output.contains("OK (1 test)"),
        "{output}"
    );
    let items = library.list_inbox()?;
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(item.assets.len(), 2);
    assert_eq!(item.metadata["comment"], "Reviewed offline passage");
    let review = library.inbox_page(false, 0)?;
    assert_eq!(review[0].id, item.id);
    assert_eq!(review[0].text, "Reviewed offline passage");
    assert!(review[0].extracted.is_empty());
    let snapshot = root.path().join("backup");
    library.backup(&snapshot)?;
    let restored = Library::restore(snapshot, root.path().join("restore"))?;
    assert_eq!(restored.list_inbox()?.len(), 1);
    assert_eq!(restored.read_capture(&item.id)?.digest()?, item.digest()?);
    for a in &item.assets {
        let data = std::fs::read(root.path().join("restore/assets").join(&a.digest))?;
        assert_eq!(hex::encode(openssl::sha::sha256(&data)), a.digest);
        println!("{} {}", a.role, a.digest);
    }
    println!(
        "one inbox item after replay and restore; {requests} HTTP responses in {:?}",
        start.elapsed()
    );
    if roam {
        println!(
            "Switch to a second trusted LAN and enter the new Mac IPv4 after a background retry:"
        );
        let mut address = String::new();
        std::io::stdin().read_line(&mut address)?;
        let address: std::net::Ipv4Addr = address.trim().parse()?;
        anyhow::ensure!(address.is_private() && address.to_string() != ip);
        let socket = TcpListener::bind((address, port))?;
        socket.set_nonblocking(true)?;
        let endpoint = format!("https://{address}:{port}");
        run_stage(
            &socket,
            &mut server,
            "resumeAfterNetworkSwitch",
            "resumeEndpoint",
            &endpoint,
        )?;
        let items = library.list_inbox()?;
        assert_eq!(items.len(), 2);
        let thought = items.iter().find(|c| c.id != item.id).unwrap();
        assert_eq!(
            thought.metadata["comment"],
            "Compare this with the resolver log."
        );
        assert!(thought.metadata["passage"].is_object());
        let backup = root.path().join("after-roam");
        library.backup(&backup)?;
        let recovered = Library::restore(backup, root.path().join("restored-thought"))?;
        assert_eq!(
            recovered.read_capture(&thought.id)?.digest()?,
            thought.digest()?
        );

        let path = root.path().join("replacement");
        let other = Library::init(&path)?;
        let mut replacement = Receiver::new(&path, Identity::generate()?, None, true)?;
        let enrollment = replacement.enrollment(&endpoint).unwrap();
        let mut pipe = Command::new("adb")
            .args([
                "shell",
                "-T",
                "run-as",
                "app.sira.android.verification",
                "sh",
                "-c",
                "'cat > enrollment'",
            ])
            .stdin(Stdio::piped())
            .spawn()?;
        pipe.stdin
            .take()
            .unwrap()
            .write_all(enrollment.as_bytes())?;
        assert!(pipe.wait()?.success());
        run_stage(
            &socket,
            &mut replacement,
            "replaceVerificationPairing",
            "replace",
            "true",
        )?;
        assert!(other.list_inbox()?.is_empty());
    }
    Ok(())
}

fn run_stage(
    socket: &TcpListener,
    server: &mut Receiver,
    method: &str,
    key: &str,
    value: &str,
) -> anyhow::Result<()> {
    let mut child = Command::new("adb")
        .args([
            "shell",
            "am",
            "instrument",
            "-w",
            "-e",
            "class",
            &format!("app.sira.android.TransferTest#{method}"),
            "-e",
            key,
            value,
            "app.sira.android.verification.test/androidx.test.runner.AndroidJUnitRunner",
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let start = Instant::now();
    while child.try_wait()?.is_none() {
        if start.elapsed() > Duration::from_secs(320) {
            child.kill()?;
            child.wait()?;
            anyhow::bail!("{method} timed out")
        }
        match socket.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false)?;
                server.handle(stream, |_, _| true)?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(e) => return Err(e.into()),
        }
    }
    let output = String::from_utf8(child.wait_with_output()?.stdout)?;
    anyhow::ensure!(output.contains("OK (1 test)"), "{output}");
    println!("{method} passed");
    Ok(())
}
