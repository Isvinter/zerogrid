//! Which pages a review has, and where photos lie on them.

use uuid::Uuid;

use super::{
    HEIGHT, MadeAs, NUMBERS_WIDTH, OPENER_PORTRAIT, OPENER_WIDTH, PHOTOS_GAP, PHOTOS_HEIGHT,
    PhotoPage, Review, ReviewChapter, ReviewKind, ReviewPage,
};
use crate::calendar::fields::fields_in;
use crate::calendar::{Cut, cover_field};
use crate::templates::Rect;

/// Where the photos of a page of them lie, in mm; the strip is below.
pub(in crate::review) fn photo_fields(cut: Cut) -> Vec<Rect> {
    fields_in(cut, PHOTOS_HEIGHT, PHOTOS_GAP)
}

impl Review {
    /// All one can look at, in their order: also a page that lost its photos, as it can get
    /// others, but none that is hidden or would say nothing. A book for the family counts
    /// nothing.
    pub fn pages(&self) -> Vec<ReviewPage> {
        let mut pages = vec![ReviewPage::Cover];
        let optional = self.optional_pages().into_iter();
        let (mut before, mut behind): (Vec<_>, Vec<_>) = optional
            .filter(|page| !self.hidden.contains(page))
            .partition(|page| *page != ReviewPage::Closing);
        pages.append(&mut before);
        for (at, chapter) in self.chapters.iter().enumerate() {
            if !chapter.month {
                pages.push(ReviewPage::Opener(at));
            }
            let photos = 0..chapter.pages.len();
            pages.extend(photos.map(|page| ReviewPage::Photos(at, page)));
        }
        pages.append(&mut behind);
        pages
    }

    /// Those of a PDF, in their order: a page without a photo is not in it.
    pub fn printed(&self) -> Vec<ReviewPage> {
        let mut pages = self.pages();
        pages.retain(|page| match *page {
            ReviewPage::Photos(chapter, page) => self.chapters[chapter].pages[page].has_photo(),
            _ => true,
        });
        pages
    }

    /// Which of the pages that can be hidden this review has something to say on, hidden or
    /// not.
    pub fn optional_pages(&self) -> Vec<ReviewPage> {
        let counts = self.order.kind != ReviewKind::Family;
        let mut pages = Vec::new();
        if counts && !self.numbers.is_empty() {
            pages.push(ReviewPage::Numbers);
        }
        if self.map.is_some() {
            pages.push(ReviewPage::Map);
        }
        if counts && !self.closing.is_empty() {
            pages.push(ReviewPage::Closing);
        }
        pages
    }

    /// Whether a page can go for good: one of photos, but not the only one of a month. A new
    /// page comes behind one that is there, so nothing could bring such a chapter back.
    pub fn can_remove(&self, page: ReviewPage) -> bool {
        let ReviewPage::Photos(chapter, page) = page else {
            return false;
        };
        let chapter = self.chapters.get(chapter);
        let chapter = chapter.filter(|chapter| page < chapter.pages.len());
        chapter.is_some_and(|chapter| !chapter.month || chapter.pages.len() > 1)
    }

    /// Whether the title of its chapter stands on a page: at the beginning of the chapter; a
    /// month has none, so there below the first photos that are printed, and if none are on
    /// its first page.
    pub fn has_title(&self, page: ReviewPage) -> bool {
        match page {
            ReviewPage::Opener(chapter) => self.chapters.get(chapter).is_some_and(|c| !c.month),
            ReviewPage::Photos(chapter, page) => {
                let month = self.chapters.get(chapter).filter(|chapter| chapter.month);
                month.is_some_and(|month| month.first_with_photo().unwrap_or(0) == page)
            }
            _ => false,
        }
    }

    /// What the user calls a chapter, which counts from 0 here.
    pub fn number_of(&self, chapter: usize) -> usize {
        let known = self.chapters.get(chapter).map(|chapter| chapter.number);
        known.filter(|number| *number > 0).unwrap_or(chapter + 1)
    }

    /// What the user calls a page, without anything private.
    pub fn page_name(&self, page: ReviewPage) -> String {
        match page {
            ReviewPage::Cover => "Deckblatt".to_owned(),
            ReviewPage::Numbers => "Das Jahr in Zahlen".to_owned(),
            ReviewPage::Map => "Das Jahr auf der Karte".to_owned(),
            ReviewPage::Opener(chapter) => {
                format!("Kapitel {}, Anfang", self.number_of(chapter))
            }
            // As one counts them on the screen, where also those without a photo are.
            ReviewPage::Photos(chapter, page) => {
                let chapter = self.number_of(chapter);
                format!("Kapitel {chapter}, Fotoseite {}", page + 1)
            }
            ReviewPage::Closing => "Schlussseite".to_owned(),
        }
    }

    /// The name of a page for a program, as "cover", "c3" for the beginning of a chapter,
    /// "c3-p2" and, if the user added it, "c3-a0". It stays when other pages come and go and
    /// is there only once. Also of a hidden page; `None` for one there is not.
    pub fn page_id(&self, page: ReviewPage) -> Option<String> {
        if !self.pages().contains(&page) && !self.optional_pages().contains(&page) {
            return None;
        }
        Some(match page {
            ReviewPage::Cover => "cover".to_owned(),
            ReviewPage::Numbers => "numbers".to_owned(),
            ReviewPage::Map => "map".to_owned(),
            ReviewPage::Opener(chapter) => format!("c{chapter}"),
            ReviewPage::Photos(chapter, at) => {
                match self.chapters.get(chapter)?.pages.get(at)?.made_as {
                    MadeAs::Unknown => format!("c{chapter}-p{at}"),
                    MadeAs::Page(made) => format!("c{chapter}-p{made}"),
                    MadeAs::Added(added) => format!("c{chapter}-a{added}"),
                }
            }
            ReviewPage::Closing => "closing".to_owned(),
        })
    }

    /// The page and the field a photo stands in. One on a hidden page is as good as free.
    pub fn place_of(&self, photo: Uuid) -> Option<(ReviewPage, usize)> {
        self.pages().into_iter().find_map(|page| {
            let fields = self.fields_on(page).into_iter();
            let field = fields.map(|(_, on)| on).position(|on| on == Some(photo))?;
            Some((page, field))
        })
    }

    /// Where photos lie on a page, in mm, with what is there; none for a page there is not.
    /// Beside a text there is a field only for a photo: without one its room is the text's.
    pub fn fields_on(&self, page: ReviewPage) -> Vec<(Rect, Option<Uuid>)> {
        let portrait = |photo: Uuid| {
            let known = self.photos.get(&photo);
            known.is_some_and(|photo| photo.height > photo.width)
        };
        let beside = |photo: Option<Uuid>, w: fn(bool) -> f32| {
            let field = |photo| Rect {
                x: 0.0,
                y: 0.0,
                w: w(portrait(photo)),
                h: HEIGHT,
            };
            Vec::from_iter(photo.map(|photo| (field(photo), Some(photo))))
        };
        match page {
            ReviewPage::Cover => beside(self.cover.photo, |portrait| cover_field(portrait).w),
            ReviewPage::Numbers => beside(self.numbers.photo, |_| NUMBERS_WIDTH),
            ReviewPage::Opener(chapter) => {
                let photo = self.chapters.get(chapter).and_then(|c| c.opener);
                beside(photo, |portrait| match portrait {
                    true => OPENER_PORTRAIT,
                    false => OPENER_WIDTH,
                })
            }
            ReviewPage::Photos(chapter, page) => {
                let chapter = self.chapters.get(chapter);
                let Some(page) = chapter.and_then(|c| c.pages.get(page)) else {
                    return Vec::new();
                };
                let photos = page.photos.iter().copied().chain(std::iter::repeat(None));
                photo_fields(page.cut).into_iter().zip(photos).collect()
            }
            ReviewPage::Map | ReviewPage::Closing => Vec::new(),
        }
    }
}

impl ReviewChapter {
    /// The first of its pages that is printed.
    pub(in crate::review) fn first_with_photo(&self) -> Option<usize> {
        self.pages.iter().position(PhotoPage::has_photo)
    }

    /// The title as it is printed.
    pub fn shown_title(&self) -> &str {
        self.own_title.as_ref().unwrap_or(&self.title)
    }

    /// The text as it is printed.
    pub fn shown_text(&self) -> &str {
        self.own_text.as_ref().unwrap_or(&self.text)
    }
}

impl PhotoPage {
    /// Without one it is not printed.
    pub fn has_photo(&self) -> bool {
        self.photos.iter().any(Option::is_some)
    }

    /// The place as it is printed.
    pub fn shown_place(&self) -> &str {
        self.own_place.as_ref().unwrap_or(&self.place)
    }
}

/// How many empty pages a print has at its end, as print shops want a multiple of
/// four.
pub fn blank_pages(review: &Review) -> usize {
    let pages = review.printed().len();
    pages.next_multiple_of(4) - pages
}
