//! After an edit the map is only asked for days that are new.

use super::*;
use crate::review::edit::testing::{change, varied};
use crate::review::{At, Chapter, OutlineEdit};

/// A list with its days known, and how often the map was asked for that.
struct Asked {
    input: ReviewInput,
    outline: Outline,
    ground: Drawn,
    known: KnownNames,
}

impl Asked {
    fn new() -> Asked {
        let input = varied();
        let spitze = peak("Beispielspitze", km(60.0), 2104);
        let horn = peak("Beispielhorn", beside(km(70.0), 100.0), 2104);
        let town = place(Town, "Beispielort", km(100.0), None);
        let mut ground = drawn(vec![spitze, horn, town]);
        ground.ground = Some(|_| 2_100.0);
        let mut asked = Asked {
            outline: outlined(&input, ReviewKind::Mixed),
            input,
            ground,
            known: KnownNames::default(),
        };
        assert!(asked.again().0 > 3);
        asked
    }

    /// How often the map is asked now, for places and for heights.
    fn again(&mut self) -> (usize, usize) {
        let before = self.counted();
        let named = name_places_again(&self.input, &self.outline, &self.ground, &mut self.known);
        let after = self.counted();
        assert!(named == name_places(&self.input, &self.outline, &self.ground));
        (after.0 - before.0, after.1 - before.1)
    }

    fn counted(&self) -> (usize, usize) {
        (self.ground.asked.get(), self.ground.asked_heights.get())
    }

    fn edit(&mut self, edit: OutlineEdit) -> (usize, usize) {
        change(&mut self.outline, &self.input, edit);
        self.again()
    }

    /// How often the map is asked for these days alone.
    fn alone(&self, days: Vec<OutlineDay>) -> (usize, usize) {
        let outline = Outline {
            chapters: vec![Chapter {
                days,
                ..self.outline.chapters[0].clone()
            }],
            ..self.outline.clone()
        };
        let before = self.counted();
        name_places(&self.input, &outline, &self.ground);
        let after = self.counted();
        // Once is for what is near home.
        (after.0 - before.0 - 1, after.1 - before.1)
    }

    /// The first two chapters with more than one day that are no months.
    fn two(&self) -> [Chapter; 2] {
        let chapters = self.outline.chapters.iter();
        let is_month = |c: &Chapter| matches!(c.kind, crate::review::ChapterKind::Month { .. });
        let mut found = chapters.filter(|c| c.days.len() > 1 && !is_month(c));
        [found.next().unwrap(), found.next().unwrap()].map(Chapter::clone)
    }
}

const NEVER: (usize, usize) = (0, 0);

#[test]
fn what_is_in_no_day_asks_the_map_nothing() {
    let mut asked = Asked::new();
    let [one, two] = asked.two();
    let title = |title: &str| OutlineEdit::Title {
        chapter: one.id,
        title: title.into(),
    };
    let edits = [
        title("Emmas Tage"),
        title(""),
        OutlineEdit::Keywords {
            chapter: one.id,
            keywords: "Eis mit Oma".into(),
        },
        OutlineEdit::TickDay {
            chapter: two.id,
            date: two.days[0].date,
            on: false,
        },
        OutlineEdit::Split {
            chapter: one.id,
            from: one.days[1].date,
        },
        OutlineEdit::Join { chapter: one.id },
        OutlineEdit::LeaveOut(At::Day {
            chapter: two.id,
            date: two.days[1].date,
        }),
        OutlineEdit::TakeBack { at: 0 },
        OutlineEdit::Move {
            from: At::Day {
                chapter: two.id,
                date: two.days[0].date,
            },
            to: Some(one.id),
        },
        OutlineEdit::LeaveOutChapter { chapter: one.id },
    ];
    for edit in edits {
        let told = format!("{edit:?}");
        assert_eq!(asked.edit(edit), NEVER, "{told}");
    }
}

#[test]
fn a_day_that_is_new_asks_only_for_itself() {
    let mut asked = Asked::new();
    let [one, _] = asked.two();
    let from = asked.outline.between[0];
    let edit = OutlineEdit::Move {
        from: At::Between(from),
        to: Some(one.id),
    };
    let times = asked.edit(edit);
    let mut days = asked.outline.chapters.iter().flat_map(|c| &c.days);
    let moved = days.find(|day| day.tours.contains(&from)).unwrap().clone();
    assert_ne!(times, NEVER);
    assert_eq!(times, asked.alone(vec![moved]));

    // Photos near a peak, for which the ground has to be known.
    let camp = At::Loose(date(5, 25));
    let times = asked.edit(OutlineEdit::Move {
        from: camp,
        to: None,
    });
    let camp = |asked: &Asked| {
        let mut chapters = asked.outline.chapters.iter();
        let chapter = chapters.find(|c| c.days[0].date == date(5, 25)).unwrap();
        (chapter.id, chapter.days[0].clone())
    };
    let (chapter, day) = camp(&asked);
    assert_eq!(times, asked.alone(vec![day]));
    assert!(times.0 > 0 && times.1 > 0);

    // The same photos, called something else.
    let times = asked.edit(OutlineEdit::Kind {
        chapter,
        date: date(5, 25),
        what: DayKind::Ski,
    });
    assert_eq!(times, asked.alone(vec![camp(&asked).1]));
    assert_ne!(times, NEVER);
}
