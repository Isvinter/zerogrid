//! The pages of a finished review, each with what can be changed on it.

use core_book::review::{
    Review, ReviewPage, blank_pages, coarse, cut_off, page_actions, review_page_key,
};
use serde::Serialize;
use uuid::Uuid;

use crate::page_photos::{PAGE, ShownPhoto, Size, shown_in};

/// What there is to see of the book. Without `Debug`, as all here: it is private.
#[derive(Serialize)]
pub struct Made {
    pub(in crate::reviews) size: Size,
    pub(in crate::reviews) pages: Vec<OpenPage>,
    /// Empty pages a print has at its end.
    pub(in crate::reviews) blank_pages: usize,
    /// The pages the user can do without that this book has something for, in their order.
    optional: Vec<OptionalPage>,
    /// Nobody knows any more how it was made, so nothing can be put back.
    proposal_lost: bool,
}

#[derive(Serialize)]
struct OptionalPage {
    page: ReviewPage,
    name: String,
    /// Then it is not in `pages`.
    hidden: bool,
}

#[derive(Serialize)]
pub struct OpenPage {
    /// It stays when other pages come and go, as "c2-p1".
    id: String,
    /// What a change names it by; that moves with the others.
    page: ReviewPage,
    /// As "Deckblatt" or "Kapitel 2, Fotoseite 1".
    name: String,
    /// Another one whenever the page looks different.
    key: String,
    fields: Vec<Field>,
    /// It has no field, but would get one with a photo, which is put in field 0.
    takes_photo: bool,
    /// Those that stand on it and can be changed.
    texts: Vec<Text>,
    /// Below the photos; `None` where there is none.
    strip: Option<Strip>,
    actions: Actions,
    /// A page for photos without one: it can be looked at, but is not in the PDF.
    empty: bool,
    /// The dpi of photos too coarse for print.
    coarse: Vec<u32>,
}

/// Where a photo is, in millimetres from the upper left corner of the page.
#[derive(Serialize)]
struct Field {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    /// `None`: the field is empty, and so is `shown`.
    photo: Option<Uuid>,
    shown: Option<ShownPhoto>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum What {
    /// Of the book on the cover, else of the chapter.
    Title,
    /// The line below the title of the book.
    Below,
    /// That of the chapter.
    Text,
    Place,
}

#[derive(Serialize)]
struct Text {
    what: What,
    /// As it is printed.
    text: String,
    /// Whether the user wrote it.
    own: bool,
    /// What it was before; `None` if nobody knows.
    proposed: Option<String>,
    /// It is too long for the page and ends in "…" there.
    cut_off: bool,
}

#[derive(Serialize)]
struct Strip {
    date: String,
    /// As it is printed.
    place: String,
    values: String,
}

#[derive(Serialize)]
struct Actions {
    /// How many fields a page for photos has; `None` where that cannot be chosen.
    count: Option<usize>,
    /// Whether there is another cut for as many photos, and another colour.
    other_cut: bool,
    other_colour: bool,
    /// Whether all but the texts is as it was made; `None`: nobody knows that, and it cannot
    /// be put back.
    as_proposed: Option<bool>,
    remove: bool,
    /// A page for photos can come behind this one, as a change wants it told.
    insert: Option<Insert>,
}

#[derive(Serialize)]
struct Insert {
    chapter: usize,
    after: Option<usize>,
}

/// `proposed`: the review as it was made, if that is known.
pub(in crate::reviews) fn made(review: &Review, proposed: Option<&Review>) -> Made {
    let coarse = coarse(review);
    let open = |page| {
        let coarse = coarse.iter().filter(|(of, _)| *of == page);
        let coarse = coarse.map(|(_, dpi)| *dpi).collect();
        open_page(review, proposed, page, coarse)
    };
    let optional = |page| OptionalPage {
        page,
        name: review.page_name(page),
        hidden: review.hidden.contains(&page),
    };
    Made {
        size: PAGE,
        pages: review.pages().into_iter().map(open).collect(),
        blank_pages: blank_pages(review),
        optional: review.optional_pages().into_iter().map(optional).collect(),
        proposal_lost: proposed.is_none(),
    }
}

fn open_page(
    review: &Review,
    proposed: Option<&Review>,
    page: ReviewPage,
    coarse: Vec<u32>,
) -> OpenPage {
    let fields = review.fields_on(page).into_iter();
    let fields = fields.map(|(place, photo)| Field {
        x: place.x,
        y: place.y,
        w: place.w,
        h: place.h,
        photo,
        shown: photo.and_then(|photo| shown_in(&review.photos, place, photo)),
    });
    let fields: Vec<Field> = fields.collect();
    let photos = match page {
        ReviewPage::Photos(chapter, page) => review.chapters[chapter].pages.get(page),
        _ => None,
    };
    let strip = photos.map(|photos| Strip {
        date: photos.date.clone(),
        place: photos.shown_place().to_owned(),
        values: photos.values.clone(),
    });
    let known = page_actions(review, proposed, page);
    let insert = match page {
        ReviewPage::Opener(chapter) => Some((chapter, None)),
        ReviewPage::Photos(chapter, page) => Some((chapter, Some(page))),
        _ => None,
    };
    let is_beside_a_text = matches!(
        page,
        ReviewPage::Cover | ReviewPage::Numbers | ReviewPage::Opener(_)
    );
    OpenPage {
        // All that are in the book have one.
        id: review.page_id(page).unwrap_or_default(),
        page,
        name: review.page_name(page),
        key: review_page_key(review, page),
        takes_photo: is_beside_a_text && fields.is_empty(),
        texts: texts(review, proposed, page),
        strip,
        actions: Actions {
            count: photos.map(|photos| photos.photos.len()),
            other_cut: known.other_cut,
            other_colour: known.other_colour,
            as_proposed: known.as_proposed,
            remove: photos.is_some(),
            insert: insert.map(|(chapter, after)| Insert { chapter, after }),
        },
        empty: photos.is_some_and(|photos| !photos.has_photo()),
        coarse,
        fields,
    }
}

fn texts(review: &Review, proposed: Option<&Review>, page: ReviewPage) -> Vec<Text> {
    let cut_off = cut_off(review, page);
    // Of the cover nobody noted what the user wrote.
    let on_cover = |what, of: fn(&Review) -> &String, cut_off| {
        let (text, proposed) = (of(review), proposed.map(of));
        Text {
            what,
            text: text.clone(),
            own: proposed.is_some_and(|proposed| proposed != text),
            proposed: proposed.cloned(),
            cut_off,
        }
    };
    let own = |what, shown: &str, own: &Option<String>, proposed: &str, cut_off| Text {
        what,
        text: shown.to_owned(),
        own: own.is_some(),
        proposed: Some(proposed.to_owned()),
        cut_off,
    };
    let mut texts = Vec::new();
    let chapter = match page {
        ReviewPage::Cover => {
            let title = on_cover(What::Title, |of| &of.cover.title, cut_off.title);
            return vec![
                title,
                on_cover(What::Below, |of| &of.cover.below, cut_off.below),
            ];
        }
        ReviewPage::Opener(chapter) | ReviewPage::Photos(chapter, _) => &review.chapters[chapter],
        _ => return texts,
    };
    if review.has_title(page) {
        let shown = chapter.shown_title();
        texts.push(own(
            What::Title,
            shown,
            &chapter.own_title,
            &chapter.title,
            cut_off.title,
        ));
    }
    if let ReviewPage::Photos(_, page) = page {
        let page = &chapter.pages[page];
        let shown = page.shown_place();
        texts.push(own(
            What::Place,
            shown,
            &page.own_place,
            &page.place,
            cut_off.place,
        ));
    } else {
        let shown = chapter.shown_text();
        texts.push(own(
            What::Text,
            shown,
            &chapter.own_text,
            &chapter.text,
            cut_off.text,
        ));
    }
    texts
}
