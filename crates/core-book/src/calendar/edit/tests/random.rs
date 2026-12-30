//! Whatever is done one after the other, the calendar stays whole.

use super::*;

/// Numbers that are the same in every run.
pub(in crate::calendar) struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % most
    }

    fn page(&mut self) -> Page {
        match self.below(13) {
            12 => Page::Cover,
            sheet => Page::Month(sheet),
        }
    }

    /// One the page could send, also for a place there is not; seldom it shows an older
    /// calendar.
    pub fn edit(&mut self, calendar: &Calendar) -> CalendarEdit {
        let edit = self.any_edit(calendar);
        match self.below(12) {
            0 => edit,
            _ => as_seen(calendar, edit),
        }
    }

    fn any_edit(&mut self, calendar: &Calendar) -> CalendarEdit {
        // Often the same sheets, so that changes meet.
        let sheet = self.below(4);
        let field = self.below(4);
        let known = calendar
            .photos
            .keys()
            .nth(self.below(calendar.photos.len()));
        let known = *known.unwrap();
        match self.below(16) {
            0 => CalendarEdit::Title(format!("Titel {}", self.below(3))),
            1 => CalendarEdit::Below(format!("Zeile {}", self.below(3))),
            2 | 3 => on_cover(known),
            4..=7 => put(sheet, field, known),
            8 => out(sheet, field),
            9 => CalendarEdit::Crop {
                photo: known,
                crop: (field > 0).then_some(Crop {
                    x: 0.3,
                    y: 0.25 * field as f32,
                }),
            },
            10 | 11 => CalendarEdit::Count {
                sheet,
                count: field + 1,
            },
            12 => CalendarEdit::NextCut { sheet },
            13 => CalendarEdit::NextColour { page: self.page() },
            _ => CalendarEdit::AsProposed { page: self.page() },
        }
    }
}

/// Nothing stands twice, and every field is there with what it needs.
pub(in crate::calendar) fn check(calendar: &Calendar, proposed: &Calendar) {
    let mut seen = BTreeSet::new();
    let on_pages = calendar.pages().flat_map(|page| calendar.on_page(page));
    for photo in on_pages.flatten() {
        assert!(seen.insert(photo), "a photo stands twice");
        assert!(calendar.photos.contains_key(&photo), "an unknown photo");
    }
    assert_eq!(calendar.sheets.len(), 12);
    for sheet in &calendar.sheets {
        let count = sheet.cut.count();
        assert_eq!((sheet.photos.len(), sheet.from.len()), (count, count));
    }
    assert!(
        proposed
            .photos
            .keys()
            .all(|id| calendar.photos.contains_key(id))
    );
}

/// A cut of the user's changes only with the number of photos, or if they want it.
fn keeps_chosen_cuts(before: &Calendar, now: &Calendar, edit: &CalendarEdit) {
    for (at, (before, now)) in before.sheets.iter().zip(&now.sheets).enumerate() {
        let is_meant = match edit {
            CalendarEdit::NextCut { sheet } => *sheet == at,
            CalendarEdit::AsProposed { page } => *page == Page::Month(at),
            _ => before.photos.len() != now.photos.len(),
        };
        if before.cut_picked && !is_meant {
            assert_eq!((now.cut, now.cut_picked), (before.cut, true), "{edit:?}");
            if let Some((with, Page::Month(sheet), field)) = edit.brings()
                && sheet == at
            {
                assert_eq!(now.photos[field], Some(with));
            }
        }
    }
}

#[test]
fn a_calendar_stays_whole_whatever_is_done() {
    let proposed = sample();
    let (mut done, mut refused) = (0, 0);
    for seed in 0..2_000 {
        let mut dice = Dice::new(seed + 1);
        let mut calendar = proposed.clone();
        for _ in 0..3 + dice.below(12) {
            let mut next = calendar.clone();
            let edit = dice.edit(&calendar);
            match apply_calendar(&mut next, &proposed, edit.clone()) {
                Err(_) => {
                    refused += 1;
                    assert!(next == calendar, "{edit:?}");
                }
                Ok(()) if next == calendar => {}
                Ok(()) => {
                    done += 1;
                    check(&next, &proposed);
                    keeps_chosen_cuts(&calendar, &next, &edit);
                    calendar = next;
                }
            }
        }
        // Page by page all goes back to what was made.
        for page in calendar.pages().collect::<Vec<_>>() {
            let edit = CalendarEdit::AsProposed { page };
            apply_calendar(&mut calendar, &proposed, edit).unwrap();
            check(&calendar, &proposed);
            assert!(is_as_proposed(&calendar, &proposed, page), "{page:?}");
        }
    }
    assert!(done > 8_000 && refused > 1_000, "{done} {refused}");
}
