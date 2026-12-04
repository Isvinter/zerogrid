use rusqlite::ErrorCode;
use thiserror::Error;
use uuid::Uuid;

/// Errors of the persistence layer.
#[derive(Debug, Error)]
pub enum StorageError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("no such record: {0}")]
    NotFound(Uuid),
    #[error(
        "database has schema version {found}, this app supports up to {supported}; \
         it was written by a newer version"
    )]
    SchemaTooNew { found: u32, supported: u32 },
    #[error("stored data is invalid: {0}")]
    Corrupt(String),
    #[error("invalid request: {0}")]
    Invalid(String),
    /// Nobody is signed in, so nothing can be created. Also for an entry
    /// without owner on a device that has an account: its creator read the
    /// scope before the first sign-in and may try again.
    #[error("no one is signed in")]
    NoOwner,
    /// The id is taken by an entry of another owner.
    #[error("the id belongs to an entry of another account")]
    OtherOwner,
}

impl StorageError {
    /// Whether there was no space left on the disk.
    pub fn is_full(&self) -> bool {
        self.has_code(ErrorCode::DiskFull)
    }

    /// Whether the data to be stored was refused, e.g. because one of its ids
    /// is taken, also by an entry of another owner. Trying again cannot help.
    pub fn is_refusal(&self) -> bool {
        matches!(self, StorageError::Invalid(_) | StorageError::OtherOwner)
            || self.has_code(ErrorCode::ConstraintViolation)
    }

    /// Whether a stored value cannot be read, not the database itself.
    pub fn is_damage(&self) -> bool {
        use rusqlite::Error;
        match self {
            StorageError::Corrupt(_) => true,
            StorageError::Sqlite(e) => matches!(
                e,
                Error::FromSqlConversionFailure(..)
                    | Error::IntegralValueOutOfRange(..)
                    | Error::InvalidColumnType(..)
                    | Error::Utf8Error(..)
            ),
            _ => false,
        }
    }

    fn has_code(&self, code: ErrorCode) -> bool {
        matches!(self, StorageError::Sqlite(e) if e.sqlite_error_code() == Some(code))
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    #[test]
    fn full_and_refused_are_told_apart() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE t (id INTEGER PRIMARY KEY NOT NULL, data BLOB)")
            .unwrap();
        let insert = |id: i64, size: i64| {
            let sql = "INSERT INTO t VALUES (?1, zeroblob(?2))";
            conn.execute(sql, [id, size]).map_err(StorageError::from)
        };
        insert(1, 1).unwrap();
        let taken = insert(1, 1).unwrap_err();
        assert!(taken.is_refusal() && !taken.is_full());
        conn.pragma_update(None, "max_page_count", 3).unwrap();
        let full = insert(2, 1 << 20).unwrap_err();
        assert!(full.is_full() && !full.is_refusal(), "{full}");
        assert!(StorageError::Invalid(String::new()).is_refusal());
        let other = StorageError::NotFound(Uuid::nil());
        assert!(!other.is_full() && !other.is_refusal());
    }
}
