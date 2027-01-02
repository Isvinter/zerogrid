//! What a log may say of a review: how much there is of each. Its texts, days and numbers
//! are private.

use std::fmt;

use super::{
    Best, BetweenBars, ClosingPage, CoverPage, MonthBar, MostLine, NumbersPage, PhotoPage, Review,
    ReviewChapter, SportLine,
};

/// Without title, days and texts, which are private.
impl fmt::Debug for Review {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Review")
            .field("version", &self.version)
            .field("id", &self.id)
            .field("order", &self.order)
            .field("cover", &self.cover)
            .field("numbers", &self.numbers)
            .field("map", &self.map)
            .field("chapters", &self.chapters)
            .field("closing", &self.closing)
            .field("photos", &self.photos.len())
            .field("hidden", &self.hidden)
            .finish()
    }
}

/// Without title and the line below, which are private.
impl fmt::Debug for CoverPage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("CoverPage")
            .field("photo", &self.photo)
            .field("colour", &self.colour)
            .field("picked", &self.picked)
            .finish_non_exhaustive()
    }
}

/// How much there is of each; the numbers are private.
impl fmt::Debug for NumbersPage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("NumbersPage")
            .field("photo", &self.photo)
            .field("figures", &self.figures.len())
            .field("rows", &self.rows.len())
            .field("has_unrecorded", &!self.unrecorded.is_empty())
            .finish()
    }
}

impl fmt::Debug for SportLine {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("SportLine").finish_non_exhaustive()
    }
}

/// How much there is of each; the numbers are private.
impl fmt::Debug for ClosingPage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ClosingPage")
            .field("between", &self.between)
            .field("most", &self.most.len())
            .field("others", &self.others.len())
            .finish()
    }
}

impl fmt::Debug for BetweenBars {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("BetweenBars")
            .field("months", &self.months.len())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for MonthBar {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("MonthBar").finish_non_exhaustive()
    }
}

impl fmt::Debug for MostLine {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("MostLine")
            .field("has_far", &self.far.is_some())
            .field("has_up", &self.up.is_some())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Best {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Best").finish_non_exhaustive()
    }
}

/// Without texts and way, which are private.
impl fmt::Debug for ReviewChapter {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewChapter")
            .field("text_chars", &self.text.chars().count())
            .field("colour", &self.colour)
            .field("opener", &self.opener)
            .field("way", &self.way.len())
            .field("pages", &self.pages)
            .field("month", &self.month)
            .field("has_own_title", &self.own_title.is_some())
            .field("has_own_text", &self.own_text.is_some())
            .field("picked", &self.picked)
            .finish_non_exhaustive()
    }
}

/// Without date, place and values, which are private.
impl fmt::Debug for PhotoPage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("PhotoPage")
            .field("cut", &self.cut)
            .field("photos", &self.photos)
            .field("cut_picked", &self.cut_picked)
            .field("has_own_place", &self.own_place.is_some())
            .field("made_as", &self.made_as)
            .finish_non_exhaustive()
    }
}
