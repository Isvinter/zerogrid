//! What is still to be done to the photo folders for an account, in a file:
//! the accounts are in another database, so that something may come between.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::books::write_whole;

const FILE: &str = "photos-pending.json";

pub struct Notes {
    file: PathBuf,
    /// Held from reading the file to writing it.
    writing: Mutex<()>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pending {
    /// Accounts that were removed from this device, or were about to be.
    pub removed: Vec<Uuid>,
    /// The account that gets the folders of no account.
    pub claim_for: Option<Uuid>,
}

impl Notes {
    pub fn at(data_dir: &Path) -> Notes {
        Notes {
            file: data_dir.join(FILE),
            writing: Mutex::default(),
        }
    }

    /// Nothing if there is no file, or none that can be read.
    pub fn read(&self) -> Pending {
        let json = fs::read(&self.file).unwrap_or_default();
        serde_json::from_slice(&json).unwrap_or_default()
    }

    pub fn change(&self, change: impl FnOnce(&mut Pending)) {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let before = self.read();
        let mut pending = before.clone();
        change(&mut pending);
        if pending == before {
            return;
        }
        let noted = match pending == Pending::default() {
            true => fs::remove_file(&self.file),
            false => serde_json::to_vec(&pending)
                .map_err(Into::into)
                .and_then(|json| write_whole(&self.file, &json)),
        };
        if let Err(e) = noted {
            eprintln!("error: what is to be done to the photo folders cannot be noted: {e}");
        }
    }
}
