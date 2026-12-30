//! Saving a book as PDF.

use std::path::Path;

use core_book::{Purpose, forget_photos, too_coarse, typeset};
use core_storage::Scope;
use uuid::Uuid;

use super::Books;
use crate::error::CommandResult;
use crate::pdf_file::{SavedPdf, Target};

impl Books {
    pub(super) fn save_pdf(
        &self,
        scope: Scope,
        id: Uuid,
        print: bool,
        to: &Path,
    ) -> CommandResult<SavedPdf> {
        let book = self.book(scope, id)?;
        // Before the pages are set, which takes a while.
        let target = Target::of(to, &self.data_dir)?;
        let purpose = match print {
            true => Purpose::Print,
            false => Purpose::Screen,
        };
        let set = typeset(&book, &self.store.folder(id), purpose);
        // The pages go with the closure, else their photos would stay.
        let made = set.and_then(|set| Ok((set.pages(), set.pdf()?)));
        // Also after a failure.
        forget_photos();
        let (pages, pdf) = made?;
        target.write(&pdf)?;
        Ok(SavedPdf {
            pages,
            coarse: too_coarse(&book),
        })
    }
}
