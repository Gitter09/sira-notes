#![cfg(all(feature = "desktop", target_os = "macos"))]

use receiver::desktop::DesktopReceiver;
use std::{path::Path, sync::Arc};

#[derive(uniffi::Object)]
pub struct ReceivingSession(DesktopReceiver);

#[derive(uniffi::Record)]
pub struct ReceivingPairingRequest {
    pub origin: String,
    pub fingerprint: String,
}

#[derive(uniffi::Record)]
pub struct ReceivingStatus {
    pub running: bool,
    pub endpoint: String,
    pub enrollment: Option<String>,
    pub request: Option<ReceivingPairingRequest>,
    pub message: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum ReceivingError {
    #[error("{message}")]
    Receiver { message: String },
}

#[uniffi::export]
pub fn start_receiving(root: String) -> Result<Arc<ReceivingSession>, ReceivingError> {
    DesktopReceiver::start(Path::new(&root))
        .map(|receiver| Arc::new(ReceivingSession(receiver)))
        .map_err(|error| ReceivingError::Receiver {
            message: format!("{error:#}"),
        })
}

#[uniffi::export]
pub fn receiving_status(session: Arc<ReceivingSession>) -> ReceivingStatus {
    let status = session.0.status();
    ReceivingStatus {
        running: status.running,
        endpoint: status.endpoint,
        enrollment: status.enrollment,
        request: status.request.map(|request| ReceivingPairingRequest {
            origin: request.origin,
            fingerprint: request.fingerprint,
        }),
        message: status.message,
        error: status.error,
    }
}

#[uniffi::export]
pub fn decide_receiving_pairing(
    session: Arc<ReceivingSession>,
    origin: String,
    approve: bool,
) -> Result<(), ReceivingError> {
    session
        .0
        .decide(&origin, approve)
        .map_err(|error| ReceivingError::Receiver {
            message: error.to_string(),
        })
}

#[uniffi::export]
pub fn stop_receiving(session: Arc<ReceivingSession>) {
    session.0.stop();
}
