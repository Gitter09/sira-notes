use receiver::pairing::{Challenge, Grant};
use std::time::{Duration, Instant};
#[test]
fn enrollment_is_one_use_and_expiring() {
    let now = Instant::now();
    let mut c = Challenge::new(now);
    let token = c.token.clone();
    assert!(!c.take("wrong", now));
    assert!(c.take(&token, now));
    assert!(!c.take(&token, now));
    let mut c = Challenge::new(now);
    assert!(!c.take(&c.token.clone(), now + Duration::from_secs(301)));
}
#[test]
fn mutual_identity_is_scoped_and_revocable() {
    let mut g = Grant {
        origin: "phone".into(),
        pin: "leaf".into(),
        library: "mac".into(),
        revoked: false,
    };
    assert!(g.allows("phone", "leaf", "mac"));
    assert!(!g.allows("other", "leaf", "mac"));
    assert!(!g.allows("phone", "other", "mac"));
    assert!(!g.allows("phone", "leaf", "other"));
    g.revoked = true;
    assert!(!g.allows("phone", "leaf", "mac"));
}
