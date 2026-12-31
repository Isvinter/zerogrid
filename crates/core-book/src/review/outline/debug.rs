//! What of an outline may be in a log.

use std::fmt;

use super::{Chapter, ChapterKind, Outline, OutlineDay, ReviewOrder};

/// Without days, title and the line below, which are private.
impl fmt::Debug for ReviewOrder {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewOrder")
            .field("kind", &self.kind)
            .field("extent", &self.extent)
            .field("persons", &self.persons.len())
            .finish_non_exhaustive()
    }
}

/// How much there is of each.
impl fmt::Debug for Outline {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Outline")
            .field("version", &self.version)
            .field("chapters", &self.chapters)
            .field("between", &self.between.len())
            .field("loose", &self.loose.len())
            .field("hints", &self.hints.len())
            .field("between_ticked", &self.between_ticked)
            .field("left_out", &self.left_out)
            .field("emptied", &self.emptied.len())
            .field("between_days", &self.between_days.len())
            .field("changed", &self.changed)
            .finish()
    }
}

/// Without title and keywords, which are private.
impl fmt::Debug for Chapter {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Chapter")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("ticked", &self.ticked)
            .field("own_title", &self.own_title)
            .field("days", &self.days)
            .finish_non_exhaustive()
    }
}

/// Without the month, as no day is told either.
impl fmt::Debug for ChapterKind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            ChapterKind::Journey => "Journey",
            ChapterKind::Group => "Group",
            ChapterKind::Month { .. } => "Month",
        })
    }
}

/// Without the date, which is private.
impl fmt::Debug for OutlineDay {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("OutlineDay")
            .field("what", &self.what)
            .field("tours", &self.tours.len())
            .field("flights", &self.flights.len())
            .field("photos", &self.photos.len())
            .field("ticked", &self.ticked)
            .finish_non_exhaustive()
    }
}
