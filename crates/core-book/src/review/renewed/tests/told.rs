//! What the user is told when something new goes where they may not look for it.

use super::*;

const ONE: &str = "1 Aufzeichnung steht jetzt unter „Weggelassen“, weil dort schon etwas von \
    ihrem Tag steht";

impl Edited {
    /// As in between, a day of the camp is left out.
    fn without_camp() -> Edited {
        let mut edited = Edited::new(ReviewKind::Outdoor);
        edited.edit(OutlineEdit::LeaveOut(At::Loose(date(5, 25))));
        edited
    }

    /// The tours of this day that are found later; the photos of the day are on the first.
    fn find(&mut self, ids: &[u128]) {
        for id in ids {
            let found = tour(*id, Activity::SkiTour, date(5, 25), [km(170.0); 2]);
            self.input.tours.push(found);
        }
        // Enough of that kind for a chapter.
        for (id, day) in (901..).zip([26, 27, 28]) {
            let more = tour(id, Activity::SkiTour, date(5, day), [km(170.0); 2]);
            add_tour(&mut self.input, more, 4);
        }
        for photo in &mut self.input.photos {
            if photo.offer.taken.date() == date(5, 25) {
                photo.from = PhotoFrom::Tour(Uuid::from_u128(ids[0]));
            }
        }
    }
}

#[test]
fn a_tour_that_goes_to_what_is_left_out_is_told() {
    let mut edited = Edited::without_camp();
    edited.find(&[900]);
    let renewed = edited.renewed();
    assert_eq!(numbers(&renewed.left_out[0].day.tours), [900]);
    assert_eq!(renewed.hints, [ONE]);
    // Told once.
    edited.outline = renewed;
    assert!(edited.renewed().hints.is_empty());
}

#[test]
fn several_are_told_together() {
    let mut edited = Edited::without_camp();
    edited.find(&[900, 950]);
    let renewed = edited.renewed();
    assert_eq!(numbers(&renewed.left_out[0].day.tours), [900, 950]);
    let told = "2 Aufzeichnungen stehen jetzt unter „Weggelassen“, weil dort schon etwas von \
        ihrem Tag steht";
    assert_eq!(renewed.hints, [told]);
}

#[test]
fn photos_that_go_there_are_not_told() {
    let mut edited = Edited::without_camp();
    let more = views(91_000, date(5, 25), 2, "Zelt", km(70.0));
    edited.input.photos.extend(more);
    let renewed = edited.renewed();
    assert_eq!(renewed.left_out[0].day.photos.len(), 5);
    assert!(renewed.hints.is_empty());
}

/// The user left it out on their own.
#[test]
fn a_tour_that_was_left_out_before_is_not_told() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.edit(OutlineEdit::LeaveOut(At::Between(Uuid::from_u128(ROUND))));
    assert!(edited.renewed().hints.is_empty());
}
