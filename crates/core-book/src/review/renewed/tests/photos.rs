//! Photos that are not to be in the book.

use super::*;
use crate::review::testing::views;

impl Edited {
    fn take_out(&mut self, at: At, id: u128) {
        let photo = Uuid::from_u128(id);
        let on = false;
        self.edit(OutlineEdit::Photo { at, photo, on });
    }

    fn out(&self) -> Vec<u128> {
        numbers(&self.renewed().without)
    }
}

/// A photo of a folder is out, one of a tour and one of a tour in between.
fn edited() -> Edited {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    let ride = At::Day {
        chapter: edited.id(RIDE),
        date: date(8, 4),
    };
    let of_ride = edited.outline.chapters[3].days[1].photos[0].as_u128();
    assert_eq!(of_ride, 200);
    edited.take_out(ride, of_ride);
    edited.take_out(At::Loose(date(5, 25)), 57_001);
    edited.take_out(At::Between(Uuid::from_u128(ROUND)), 72_000);
    edited
}

#[test]
fn what_is_taken_out_stays_so_with_more_photos() {
    let mut edited = edited();
    let more = views(80_000, date(5, 25), 2, "Zelt", km(70.0));
    edited.input.photos.extend(more);
    assert_eq!(edited.out(), [200, 57_001, 72_000]);
    let loose = &edited.renewed().loose[0];
    assert_eq!(loose.photos.len(), 5);
}

#[test]
fn what_is_gone_is_forgotten_and_what_is_away_is_not() {
    let mut edited = edited();
    let back = unplug(&mut edited.input, is_of_folder);
    assert_eq!(edited.out(), [200, 57_001, 72_000]);
    edited.outline = edited.renewed();
    plug_in(&mut edited.input, back);
    assert_eq!(edited.out(), [200, 57_001, 72_000]);

    lose_values(&mut edited.input, |_| true);
    assert_eq!(edited.out(), [200, 57_001, 72_000]);

    let gone = Uuid::from_u128(57_001);
    edited.input.photos.retain(|photo| photo.offer.id != gone);
    assert_eq!(edited.out(), [200, 72_000]);
}
