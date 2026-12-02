use core_app::AppError;
use core_storage::StorageError;
use serde::Serialize;

/// Error as the frontend sees it: a stable code for translation plus details.
#[derive(Debug, Clone, Serialize)]
pub struct CommandError {
    pub code: &'static str,
    pub message: String,
}

impl From<AppError> for CommandError {
    fn from(e: AppError) -> Self {
        let code = match e {
            // Not trouble with the database: the page reads its list again.
            AppError::Storage(StorageError::NotFound(_)) => "not_found",
            _ => e.code(),
        };
        Self {
            code,
            message: e.to_string(),
        }
    }
}

impl From<region_builder::BuildError> for CommandError {
    fn from(e: region_builder::BuildError) -> Self {
        Self {
            code: e.code(),
            message: e.to_string(),
        }
    }
}

impl CommandError {
    /// A background task of a command did not run to completion.
    pub fn task(e: &dyn std::fmt::Display) -> Self {
        Self {
            code: "unknown",
            message: e.to_string(),
        }
    }

    /// The share server cannot listen on `port`, mostly because it is taken.
    pub fn share(port: u16, e: &std::io::Error) -> Self {
        Self {
            code: "share",
            message: format!("Port {port}: {e}"),
        }
    }

    /// Pairing needs sharing that runs.
    pub fn share_off() -> Self {
        Self {
            code: "share_off",
            message: "the share is off".to_owned(),
        }
    }

    /// Pairing needs an address to show.
    pub fn no_address() -> Self {
        Self {
            code: "share_no_address",
            message: "no home network address".to_owned(),
        }
    }

    /// Base cannot receive tours: the receiver could not be made.
    pub fn unavailable(reason: &str) -> Self {
        Self {
            code: "transfer_unavailable",
            message: reason.to_owned(),
        }
    }

    pub fn io(path: &str, e: &std::io::Error) -> Self {
        Self {
            code: "io",
            message: format!("{path}: {e}"),
        }
    }
}

pub type CommandResult<T> = Result<T, CommandError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_gone_can_be_told_from_other_trouble() {
        let code = |e: StorageError| CommandError::from(AppError::from(e)).code;
        assert_eq!(code(StorageError::NotFound(uuid::Uuid::nil())), "not_found");
        assert_eq!(code(StorageError::Corrupt(String::new())), "storage");
    }
}
