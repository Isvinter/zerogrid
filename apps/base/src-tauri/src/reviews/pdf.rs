//! Saving a review as PDF.

use std::path::Path;

use core_book::Purpose;
use core_book::review::{blank_pages, coarse, review_pdf};
use core_storage::Scope;
use uuid::Uuid;

use super::{Reviews, pages_failed};
use crate::error::CommandResult;
use crate::pdf_file::{SavedPdf, Target};

impl Reviews {
    pub(super) fn save_pdf(
        &self,
        scope: &dyn Fn() -> Scope,
        id: Uuid,
        print: bool,
        to: &Path,
    ) -> CommandResult<SavedPdf> {
        let review = self.review(scope(), id)?;
        // Before the pages are set, which takes a while.
        let target = Target::of(to, &self.data_dir)?;
        let (purpose, blanks) = match print {
            true => (Purpose::Print, blank_pages(&review)),
            false => (Purpose::Screen, 0),
        };
        let pdf = review_pdf(&review, &self.store.folder(id), purpose);
        let pdf = pdf.map_err(|_| pages_failed())?;
        // Another account may have been opened meanwhile.
        self.state(scope(), id)?;
        target.write(&pdf)?;
        let coarse = coarse(&review).into_iter();
        Ok(SavedPdf {
            pages: review.printed().len() + blanks,
            coarse: coarse
                .map(|(page, dpi)| (review.page_name(page), dpi))
                .collect(),
        })
    }
}
