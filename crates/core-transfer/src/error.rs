use thiserror::Error;

/// Why pairing with Base, or sending something to it, failed. Carries no
/// details, so that no key can end up in a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TransferError {
    #[error("Base cannot be reached")]
    Unreachable,
    #[error("the connection to Base was interrupted")]
    Interrupted,
    #[error("not paired with Base")]
    NotPaired,
    #[error("another Base answered")]
    WrongBase,
    #[error("Base speaks another version of the protocol")]
    Version,
    /// Base is older than the app: it does not know the kind `flight`.
    #[error("Base is too old for this")]
    BaseOutdated,
    #[error("not enough free space on Base")]
    BaseFull,
    #[error("Base rejected the request")]
    Rejected,
    #[error("another transfer is in progress")]
    Busy,
    #[error("not a pairing code")]
    PairCode,
    #[error("the pairing code has expired")]
    PairExpired,
    #[error("the pairing code was already used by another device")]
    PairUsed,
    #[error("internal error of the transfer")]
    Internal,
}

impl TransferError {
    /// Stable identifier, like `AppError::code` of the application.
    pub fn code(&self) -> &'static str {
        match self {
            TransferError::Unreachable => "transfer_unreachable",
            TransferError::Interrupted => "transfer_interrupted",
            TransferError::NotPaired => "transfer_not_paired",
            TransferError::WrongBase => "transfer_wrong_base",
            TransferError::Version => "transfer_version",
            TransferError::BaseOutdated => "transfer_base_outdated",
            TransferError::BaseFull => "transfer_base_full",
            TransferError::Rejected => "transfer_rejected",
            TransferError::Busy => "transfer_busy",
            TransferError::PairCode => "transfer_pair_code",
            TransferError::PairExpired => "transfer_pair_expired",
            TransferError::PairUsed => "transfer_pair_used",
            TransferError::Internal => "transfer_internal",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_stable() {
        assert_eq!(TransferError::BaseOutdated.code(), "transfer_base_outdated");
        assert_eq!(TransferError::Unreachable.code(), "transfer_unreachable");
    }
}
