//! All there is for Typst: it sees nothing else.

use std::collections::HashMap;
use std::sync::LazyLock;

use typst::diag::{FileError, FileResult, SourceDiagnostic, Warned};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, World};
use typst_layout::PagedDocument;

use super::Typeset;
use super::fonts::{FONTS, Fonts};
use crate::BookError;

pub(super) const TEMPLATE: &str = include_str!("../typst/tourenbuch.typ");
const TEMPLATE_NAME: &str = "tourenbuch.typ";
pub(super) const DATA_NAME: &str = "book.json";

/// Read once, not for every preview.
pub(super) static TEMPLATE_SOURCE: LazyLock<Option<Source>> =
    LazyLock::new(|| source_of(TEMPLATE).ok());

pub(super) fn source_of(template: &str) -> Result<Source, BookError> {
    named_source(TEMPLATE_NAME, template)
}

/// A template with the name it has in messages.
pub(crate) fn named_source(name: &str, template: &str) -> Result<Source, BookError> {
    Ok(Source::new(file_id(name)?, template.to_owned()))
}

/// All there is for Typst: the template, the files in memory and the fonts.
struct Memory {
    main: Source,
    files: HashMap<FileId, Bytes>,
    fonts: &'static Fonts,
}

fn file_id(name: &str) -> Result<FileId, BookError> {
    let path = VirtualPath::new(name).map_err(|e| BookError::Typeset(e.to_string()))?;
    Ok(RootedPath::new(VirtualRoot::Project, path).intern())
}

/// Sets a book.
pub(super) fn compile(main: Source, files: HashMap<String, Vec<u8>>) -> Result<Typeset, BookError> {
    compile_with(&FONTS, main, files)
}

/// Sets the pages of `main`, which sees `files` by their names.
pub(crate) fn compile_with(
    fonts: &'static Fonts,
    main: Source,
    files: HashMap<String, Vec<u8>>,
) -> Result<Typeset, BookError> {
    if !fonts.complete {
        return Err(BookError::Typeset("a font cannot be read".to_owned()));
    }
    let memory = Memory {
        main,
        files: files
            .into_iter()
            .map(|(name, bytes)| Ok((file_id(&name)?, Bytes::new(bytes))))
            .collect::<Result<_, BookError>>()?,
        fonts,
    };
    let Warned { output, warnings } = typst::compile::<PagedDocument>(&memory);
    // Typst remembers what it did, photos included; two books are enough.
    typst::comemo::evict(2);
    Ok(Typeset {
        document: output.map_err(|e| refused(&e))?,
        warnings: warnings.iter().map(|w| w.message.to_string()).collect(),
    })
}

/// Gives back the decoded photos of the pages set last, which Typst keeps. Call
/// it once a [`Typeset`] is dropped: of a whole book they are a gigabyte. What
/// another thread is setting or drawing stays correct, it only decodes anew.
pub fn forget_photos() {
    typst::comemo::evict(0);
}

pub(super) fn refused(errors: &[SourceDiagnostic]) -> BookError {
    let errors: Vec<&str> = errors.iter().map(|e| e.message.as_str()).collect();
    BookError::Typeset(errors.join("; "))
}

impl World for Memory {
    fn library(&self) -> &LazyHash<Library> {
        &self.fonts.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.fonts.book
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(not_there(id))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.files.get(&id).cloned().ok_or_else(|| not_there(id))
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.fonts.get(index).cloned()
    }

    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        None
    }
}

fn not_there(id: FileId) -> FileError {
    FileError::NotFound(id.get().vpath().get_without_slash().into())
}
