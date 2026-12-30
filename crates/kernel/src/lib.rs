mod anchor;
mod assets;
mod backup;
mod capture;
mod client;
mod conversation;
mod document;
mod identity;
mod inbox;
mod interchange;
mod knowledge;
mod markdown;
mod mirror;
mod outbox;
mod query;
mod relation;
mod store;
mod views;

pub use client::{ClientQuery, ClientReply};
pub use inbox::InboxItem;
pub use mirror::{
    HistoryFilter, HistoryPage, HistoryRow, Mirror, MirrorFeed, MirrorUpdate, ReadingPage,
    ReadingPassage, ShelfPage, ShelfRow,
};

pub use capture::*;
pub use outbox::*;
pub use store::*;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Corrupt(String),
    #[error("{0}")]
    Unsupported(String),
    #[error("cursor does not match this query and library sequence")]
    StaleCursor,
    #[error("library is busy")]
    Busy,
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Sql(rusqlite::Error),
    #[error("invalid JSON at line {}, column {}", .0.line(), .0.column())]
    Json(#[from] serde_json::Error),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid(_) | Self::Json(_) => "invalid_input",
            Self::Conflict(_) => "conflict",
            Self::NotFound(_) => "not_found",
            Self::Corrupt(_) => "corrupt_data",
            Self::Unsupported(_) => "unsupported_version",
            Self::Busy => "busy",
            Self::StaleCursor => "stale_cursor",
            Self::Sql(rusqlite::Error::SqliteFailure(error, _))
                if matches!(
                    error.code,
                    rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase
                ) =>
            {
                "corrupt_data"
            }
            Self::Sql(_) | Self::Io(_) => "io_error",
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        if let rusqlite::Error::SqliteFailure(failure, _) = &error
            && matches!(
                failure.code,
                rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
            )
        {
            Self::Busy
        } else {
            Self::Sql(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Error;
    use rusqlite::{Error as SqlError, ffi};

    #[test]
    fn sqlite_contention_returns_the_retryable_busy_code() {
        for code in [
            ffi::SQLITE_BUSY,
            ffi::SQLITE_BUSY_SNAPSHOT,
            ffi::SQLITE_LOCKED,
        ] {
            let error = Error::from(SqlError::SqliteFailure(ffi::Error::new(code), None));
            assert!(matches!(error, Error::Busy));
            assert_eq!(error.code(), "busy");
        }
    }
}
