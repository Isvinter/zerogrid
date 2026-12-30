//! Saving a calendar as PDF.

use std::path::Path;

use core_book::Purpose;
use core_book::calendar::{calendar_pdf, coarse};
use core_storage::Scope;
use uuid::Uuid;

use super::{Calendars, pages_failed};
use crate::error::CommandResult;
use crate::pdf_file::{SavedPdf, Target};

impl Calendars {
    pub(super) fn save_pdf(
        &self,
        scope: &dyn Fn() -> Scope,
        id: Uuid,
        print: bool,
        to: &Path,
    ) -> CommandResult<SavedPdf> {
        let calendar = self.calendar(scope(), id)?;
        // Before the pages are set, which takes a while.
        let target = Target::of(to, &self.data_dir)?;
        let purpose = match print {
            true => Purpose::Print,
            false => Purpose::Screen,
        };
        let pdf = calendar_pdf(&calendar, &self.store.folder(id), purpose);
        let pdf = pdf.map_err(|_| pages_failed())?;
        // Another account may have been opened meanwhile.
        self.state(scope(), id)?;
        target.write(&pdf)?;
        let coarse = coarse(&calendar).into_iter();
        Ok(SavedPdf {
            pages: calendar.pages().count(),
            coarse: coarse
                .map(|(page, dpi)| (calendar.page_name(page), dpi))
                .collect(),
        })
    }
}
