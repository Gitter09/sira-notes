use anyhow::{Result, ensure};
use openssl::{
    asn1::{Asn1Integer, Asn1Time},
    bn::BigNum,
    ec::{EcGroup, EcKey},
    hash::MessageDigest,
    nid::Nid,
    pkey::PKey,
    ssl::{SslAcceptor, SslMethod, SslSessionCacheMode, SslVerifyMode},
    x509::{
        X509, X509NameBuilder,
        extension::{BasicConstraints, ExtendedKeyUsage, KeyUsage},
    },
};
use security_framework::passwords::{get_generic_password, set_generic_password};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use uuid::Uuid;

pub struct Challenge {
    pub token: String,
    until: Instant,
}
impl Challenge {
    pub fn new(now: Instant) -> Self {
        Self {
            token: format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple()),
            until: now + Duration::from_secs(300),
        }
    }
    pub(crate) fn deadline(&self) -> Instant {
        self.until
    }

    pub fn take(&mut self, value: &str, now: Instant) -> bool {
        if now >= self.until || self.token.is_empty() || self.token != value {
            return false;
        }
        self.token.clear();
        true
    }
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Grant {
    pub origin: String,
    pub pin: String,
    pub library: String,
    pub revoked: bool,
}
impl Grant {
    pub fn allows(&self, origin: &str, pin: &str, library: &str) -> bool {
        !self.revoked && self.origin == origin && self.pin == pin && self.library == library
    }
}
#[derive(Serialize, Deserialize)]
pub struct Identity {
    key: Vec<u8>,
    cert: Vec<u8>,
    pub grants: Vec<Grant>,
}
const SERVICE: &str = "local.learning.receiver.v1";
impl Identity {
    pub fn load(account: &str) -> Result<Self> {
        match get_generic_password(SERVICE, account) {
            Ok(data) => Ok(serde_json::from_slice(&data)?),
            Err(e) if e.code() == -25300 => {
                let identity = Self::generate()?;
                identity.save(account)?;
                Ok(identity)
            }
            Err(e) => Err(e.into()),
        }
    }
    pub fn save(&self, account: &str) -> Result<()> {
        Ok(set_generic_password(
            SERVICE,
            account,
            &serde_json::to_vec(self)?,
        )?)
    }
    pub fn generate() -> Result<Self> {
        let group = EcGroup::from_curve_name(Nid::X9_62_PRIME256V1)?;
        let key = PKey::from_ec_key(EcKey::generate(&group)?)?;
        let mut name = X509NameBuilder::new()?;
        name.append_entry_by_text("CN", "Sira")?;
        let name = name.build();
        let mut c = X509::builder()?;
        c.set_version(2)?;
        let n = BigNum::from_slice(Uuid::new_v4().as_bytes())?;
        let serial = Asn1Integer::from_bn(&n)?;
        c.set_serial_number(&serial)?;
        c.set_subject_name(&name)?;
        c.set_issuer_name(&name)?;
        c.set_pubkey(&key)?;
        let from = Asn1Time::days_from_now(0)?;
        let to = Asn1Time::days_from_now(3650)?;
        c.set_not_before(&from)?;
        c.set_not_after(&to)?;
        c.append_extension(BasicConstraints::new().critical().build()?)?;
        c.append_extension(KeyUsage::new().digital_signature().build()?)?;
        c.append_extension(ExtendedKeyUsage::new().server_auth().build()?)?;
        c.sign(&key, MessageDigest::sha256())?;
        Ok(Self {
            key: key.private_key_to_der()?,
            cert: c.build().to_der()?,
            grants: vec![],
        })
    }
    pub fn certificate(&self) -> String {
        openssl::base64::encode_block(&self.cert)
    }
    pub fn pin(&self) -> String {
        hex::encode(openssl::sha::sha256(&self.cert))
    }
    pub fn acceptor(&self) -> Result<SslAcceptor> {
        let mut ctx = SslAcceptor::mozilla_intermediate_v5(SslMethod::tls_server())?;
        let key = PKey::private_key_from_der(&self.key)?;
        let cert = X509::from_der(&self.cert)?;
        ctx.set_certificate(&cert)?;
        ctx.set_private_key(&key)?;
        ctx.check_private_key()?;
        ctx.set_session_cache_mode(SslSessionCacheMode::OFF);
        ctx.set_num_tickets(0)?;
        // Android generates a self-signed leaf. TLS proves possession; the request gate
        // checks the exact enrolled DER fingerprint before processing any capture.
        ctx.set_verify_callback(
            SslVerifyMode::PEER | SslVerifyMode::FAIL_IF_NO_PEER_CERT,
            |valid, x| valid || (x.error_depth() == 0 && x.error().as_raw() == 18),
        );
        Ok(ctx.build())
    }
    pub fn revoke(&mut self, origin: &str) -> Result<()> {
        let grant = self.grants.iter_mut().find(|g| g.origin == origin);
        ensure!(grant.is_some(), "unknown device");
        grant.unwrap().revoked = true;
        Ok(())
    }
}
