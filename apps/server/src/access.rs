//! Who may read or change what a user owns.

use uuid::Uuid;

use crate::accounts::Caller;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
}

/// The one place that decides whether `caller` may touch what `owner` owns. Today: only the owner.
pub fn allowed(caller: &Caller, owner: Uuid, access: Access) -> bool {
    match access {
        Access::Read | Access::Write => caller.user.id == owner,
    }
}
