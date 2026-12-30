use kernel::{CaptureManifest, Library};
use openssl::{
    asn1::Asn1Time,
    bn::BigNum,
    ec::{EcGroup, EcKey},
    hash::MessageDigest,
    nid::Nid,
    pkey::PKey,
    ssl::{SslConnector, SslMethod},
    x509::{X509, X509NameBuilder},
};
use receiver::{
    Receiver,
    pairing::{Grant, Identity},
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};

const ORIGIN: &str = "01944160-0000-7000-8000-000000000002";
const PHOTO: &[u8] = include_bytes!("../../../fixtures/media/photo.png");
const AUDIO: &[u8] = include_bytes!("../../../fixtures/media/audio.wav");

fn client() -> anyhow::Result<(SslConnector, String)> {
    let group = EcGroup::from_curve_name(Nid::X9_62_PRIME256V1)?;
    let key = PKey::from_ec_key(EcKey::generate(&group)?)?;
    let mut name = X509NameBuilder::new()?;
    name.append_entry_by_text("CN", "mirror test")?;
    let name = name.build();
    let mut cert = X509::builder()?;
    cert.set_version(2)?;
    let serial = BigNum::from_u32(1)?.to_asn1_integer()?;
    cert.set_serial_number(&serial)?;
    cert.set_subject_name(&name)?;
    cert.set_issuer_name(&name)?;
    cert.set_pubkey(&key)?;
    let from = Asn1Time::days_from_now(0)?;
    let to = Asn1Time::days_from_now(1)?;
    cert.set_not_before(&from)?;
    cert.set_not_after(&to)?;
    cert.sign(&key, MessageDigest::sha256())?;
    let cert = cert.build();
    let mut connector = SslConnector::builder(SslMethod::tls_client())?;
    connector.set_certificate(&cert)?;
    connector.set_private_key(&key)?;
    Ok((
        connector.build(),
        hex::encode(cert.digest(MessageDigest::sha256())?),
    ))
}

fn post(
    receiver: &mut Receiver,
    client: &SslConnector,
    server_pin: &str,
    library: &str,
    path: &str,
    length: u64,
    body: &[u8],
) -> anyhow::Result<(u16, Vec<u8>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    thread::scope(|scope| {
        let server = scope.spawn(move || receiver.handle(listener.accept()?.0, |_, _| true));
        let result = (|| {
            let socket = TcpStream::connect(address)?;
            socket.set_read_timeout(Some(Duration::from_secs(5)))?;
            socket.set_write_timeout(Some(Duration::from_secs(5)))?;
            let mut config = client.configure()?;
            config.set_verify(openssl::ssl::SslVerifyMode::NONE);
            config.set_verify_hostname(false);
            let mut tls = config.connect("localhost", socket)?;
            let peer = tls.ssl().peer_certificate().unwrap();
            assert_eq!(
                hex::encode(peer.digest(MessageDigest::sha256())?),
                server_pin
            );
            write!(
                tls,
                "POST {path} HTTP/1.1\r\nX-Library-Id: {library}\r\nContent-Length: {length}\r\n\r\n"
            )?;
            tls.write_all(body)?;
            let mut tls = BufReader::new(tls);
            let mut line = String::new();
            tls.read_line(&mut line)?;
            let status = line.split_whitespace().nth(1).unwrap().parse()?;
            let mut length = None;
            loop {
                line.clear();
                assert_ne!(tls.read_line(&mut line)?, 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.strip_prefix("Content-Length: ") {
                    length = Some(value.trim().parse()?);
                }
            }
            let mut bytes = vec![0; length.unwrap()];
            tls.read_exact(&mut bytes)?;
            let mut extra = Vec::new();
            tls.read_to_end(&mut extra)?;
            assert!(extra.is_empty());
            Ok((status, bytes))
        })();
        server.join().unwrap()?;
        result
    })
}

#[test]
fn mirror_requires_a_run_grant_for_the_active_pair() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("library");
    let mut library = Library::init(&path)?;
    let id = library.id()?;
    let manifest = CaptureManifest::parse(include_str!("../../../fixtures/capture-media-v1.json"))?;
    let photo = root.path().join("photo");
    let audio = root.path().join("audio");
    std::fs::write(&photo, PHOTO)?;
    std::fs::write(&audio, AUDIO)?;
    library.import_capture(&manifest, &[photo, audio])?;
    let note = library.operate(
        "create",
        json!({"kind":"note","text":"draft","client_id":"mac","request_id":"first"}),
    )?;
    let asset = format!("/v1/mirror/assets/{}", manifest.assets[0].digest);
    let (client, pin) = client()?;
    let (other, _) = self::client()?;
    let mut identity = Identity::generate()?;
    let server_pin = identity.pin();
    identity.grants.push(Grant {
        origin: ORIGIN.into(),
        pin,
        library: id.clone(),
        revoked: false,
    });
    let revoked = {
        let mut copy = Identity::generate()?;
        copy.grants.clone_from(&identity.grants);
        copy.revoke(ORIGIN)?;
        copy
    };
    let mut server = Receiver::new(&path, identity, None, true)?;
    assert_eq!(
        post(&mut server, &client, &server_pin, &id, &asset, 0, b"")?.0,
        403
    );
    assert_eq!(
        post(
            &mut server,
            &client,
            &server_pin,
            &id,
            "/v1/mirror",
            1,
            b"{"
        )?
        .0,
        403
    );
    server.enable_mirror(ORIGIN)?;
    let mut phone = kernel::Mirror::open(&root.path().join("phone"), &id)?;
    let inventory = phone.inventory()?;
    let (status, body) = post(
        &mut server,
        &client,
        &server_pin,
        &id,
        "/v1/mirror",
        inventory.len() as u64,
        &inventory,
    )?;
    assert_eq!(status, 200);
    phone.apply(&body)?;
    library.operate("update",json!({"action":"edit","id":note["block_id"],"text":"corrected","expected_version":1,"note_version":1,"client_id":"mac","request_id":"edit"}))?;
    let key = phone.checkpoint()?;
    let refresh = |server: &mut Receiver, client: &SslConnector| {
        post(
            server,
            client,
            &server_pin,
            &id,
            "/v1/mirror",
            key.len() as u64,
            &key,
        )
    };
    assert_eq!(refresh(&mut server, &other)?.0, 403);
    let (status, edit) = refresh(&mut server, &client)?;
    assert_eq!(status, 200);
    assert_eq!(serde_json::from_slice::<Value>(&edit)?["format"], 2);
    assert_eq!(refresh(&mut server, &client)?.0, 428);
    phone.apply(&edit)?;
    assert_eq!(
        phone
            .query(kernel::ClientQuery::Search(json!({"text":"corrected"})))?
            .result["items"][0]["id"],
        note["block_id"]
    );
    assert_eq!(
        phone
            .query(kernel::ClientQuery::Read(json!({"id":manifest.id})))?
            .result["assets"][0]["digest"],
        manifest.assets[0].digest
    );
    assert_eq!(
        post(&mut server, &client, &server_pin, "wrong", &asset, 0, b"")?.0,
        403
    );
    assert_eq!(
        post(&mut server, &other, &server_pin, &id, &asset, 0, b"")?.0,
        403
    );
    assert_eq!(
        post(
            &mut server,
            &client,
            &server_pin,
            &id,
            "/v1/mirror",
            1,
            b"{"
        )?
        .0,
        400
    );
    assert_eq!(
        post(
            &mut server,
            &client,
            &server_pin,
            &id,
            "/v1/mirror",
            32 * 1024 * 1024 + 1,
            b""
        )?
        .0,
        413
    );
    assert_eq!(
        post(&mut server, &client, &server_pin, &id, &asset, 1, b"x")?.0,
        400
    );
    assert_eq!(
        post(&mut server, &client, &server_pin, &id, &asset, 0, b"")?,
        (200, PHOTO.to_vec())
    );

    server.disable_mirror();
    assert_eq!(
        post(&mut server, &client, &server_pin, &id, &asset, 0, b"")?.0,
        403
    );
    assert_eq!(
        phone
            .query(kernel::ClientQuery::Search(json!({"text":"corrected"})))?
            .result["items"][0]["id"],
        note["block_id"]
    );
    server.enable_mirror(ORIGIN)?;

    let enrollment: Value = serde_json::from_str(&server.enrollment("https://localhost").unwrap())?;
    let der = openssl::base64::decode_block(enrollment["certificate"].as_str().unwrap())?;
    assert_eq!(hex::encode(openssl::sha::sha256(&der)), server_pin);
    qrcode::QrCode::new(enrollment.to_string().as_bytes())?;
    let pair = serde_json::to_vec(
        &json!({"origin_device": ORIGIN, "library_id": id, "token": enrollment["token"]}),
    )?;
    assert_eq!(
        post(
            &mut server,
            &client,
            &server_pin,
            &id,
            "/v1/pair",
            pair.len() as u64,
            &pair
        )?
        .0,
        200
    );
    assert_eq!(
        post(&mut server, &client, &server_pin, &id, &asset, 0, b"")?.0,
        403
    );
    drop(server);

    let server_pin = revoked.pin();
    let mut server = Receiver::new(&path, revoked, None, false)?;
    assert!(server.enable_mirror(ORIGIN).is_err());
    assert_eq!(
        post(&mut server, &client, &server_pin, &id, &asset, 0, b"")?.0,
        403
    );
    Ok(())
}
