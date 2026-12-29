use std::collections::BTreeSet;

use uuid::Uuid;

use super::super::book::tests::{birthday, empty};
use super::*;
use crate::calendar::{Holidays, OwnDay, sheet};

/// Beside "September 2028" there is less than this.
const ROOM: f32 = 195.0;

fn december(own: &[OwnDay]) -> Sheet {
    sheet(2028, 12, &Holidays::default(), own, &BTreeSet::new())
}

fn birthdays(names: &[&str]) -> Vec<OwnDay> {
    let names = names.iter().enumerate();
    names
        .map(|(at, name)| birthday(at as u128, name, (12, 2 + 3 * at as u8)))
        .collect()
}

/// What stands in the lines, as "3. Geburtstag Emma".
fn written(placed: &Placed) -> Vec<Vec<String>> {
    let text = |entry: &Entry| format!("{} {}", entry.number(), entry.text);
    let lines = placed.lines.iter();
    lines.map(|line| line.iter().map(text).collect()).collect()
}

#[test]
fn few_entries_stand_in_one_line() {
    let placed = placed(&december(&birthdays(&["Emma", "Opa"])), ROOM);
    assert_eq!(placed.size, 4.6);
    assert_eq!(
        written(&placed),
        [["2. Geburtstag Emma", "5. Geburtstag Opa"]]
    );
    assert_eq!(placed.no_room, []);
    assert!(written(&self::placed(&december(&[]), ROOM)).is_empty());
}

#[test]
fn eight_birthdays_take_two_smaller_lines() {
    let names = ["Emma", "Opa", "Oma", "Paul", "Emma", "Opa", "Oma", "Paul"];
    let placed = placed(&december(&birthdays(&names)), ROOM);
    assert!(placed.size < 4.6 && placed.size >= 3.4, "{}", placed.size);
    let lines = written(&placed);
    assert_eq!(lines.len(), 2);
    // Of about the same length, and in the order of the days.
    assert_eq!((lines[0].len(), lines[1].len()), (4, 4));
    assert!(lines.concat()[7].starts_with("23."));
    assert_eq!(placed.no_room, []);
}

#[test]
fn a_name_of_sixty_characters_is_there_or_told() {
    let name = "Maximiliane-Alexandra von und zu der Hohenstein-Burghausen X";
    assert_eq!(name.chars().count(), 60);
    let alone = placed(&december(&birthdays(&[name])), ROOM);
    assert_eq!(written(&alone).concat().len(), 1);
    // Wider than any line.
    let wide = placed(&december(&birthdays(&["Emma", &"M".repeat(80)])), ROOM);
    assert_eq!(written(&wide), [["2. Geburtstag Emma"]]);
    assert_eq!(wide.no_room.len(), 1);
    assert_eq!(wide.no_room[0].0.own, Some(Uuid::from_u128(1)));
    assert_eq!(wide.no_room[0].1, LeftOut::NoRoom);
}

#[test]
fn what_finds_no_room_is_told_and_all_else_stands_there() {
    for count in 0..=60_u128 {
        let own: Vec<OwnDay> = (0..count)
            .map(|at| birthday(at, "Emma Maria", (12, 1 + (at / 2) as u8)))
            .collect();
        let sheet = december(&own);
        let placed = placed(&sheet, ROOM);
        assert_eq!(
            placed.lines.concat().len() + placed.no_room.len(),
            count as usize
        );
        assert!(placed.lines.len() <= 2 && placed.size >= 3.4);
        assert_eq!(placed.no_room.is_empty(), count <= 8, "{count}");
        for line in &placed.lines {
            assert!(line_width(line) * placed.size <= ROOM);
        }
    }
}

#[test]
fn signs_are_left_out_and_unknown_letters_told() {
    let names = ["Emma \u{1f382}", "Оля", "小明", "\u{1f389}"];
    let mut own = birthdays(&names);
    own[3].kind = crate::calendar::OwnKind::Yearly;
    let placed = placed(&december(&own), ROOM);
    assert_eq!(
        written(&placed),
        [["2. Geburtstag Emma", "5. Geburtstag Оля"]]
    );
    let told = |placed: &Placed| -> Vec<(String, LeftOut)> {
        let told = placed.no_room.iter();
        told.map(|(entry, why)| (entry.text.clone(), *why))
            .collect()
    };
    let letters = |text: &str| (text.to_owned(), LeftOut::NoLetters);
    let expected = [letters("Geburtstag 小明"), letters("\u{1f389}")];
    assert_eq!(told(&placed), expected);
    // Each has its own reason, also where others find no room.
    own.push(birthday(9, &"M".repeat(80), (12, 6)));
    let placed = self::placed(&december(&own), ROOM);
    let wide = (format!("Geburtstag {}", "M".repeat(80)), LeftOut::NoRoom);
    let [first, last] = expected;
    assert_eq!(told(&placed), [wide, first, last]);
}

#[test]
fn what_is_told_is_what_is_not_in_the_strip() {
    let mut calendar = empty((2027, 7));
    calendar.own = (0..40)
        .map(|at| birthday(at, "Emma Maria", (6, 1 + (at / 2) as u8)))
        .collect();
    let told = no_room(&calendar);
    assert!(!told.is_empty() && told.iter().all(|(sheet, ..)| *sheet == 11));
    let drawn: usize = strip(&calendar, 11)
        .lines
        .iter()
        .flat_map(|line| &line.parts)
        .filter(|part| part.text == "Geburtstag Emma Maria")
        .count();
    assert_eq!(drawn + told.len(), 40);
    // What one hides needs no room.
    calendar.hidden = calendar.own.iter().map(|own| own.id).collect();
    assert_eq!(no_room(&calendar), []);
}

#[test]
fn the_days_stand_in_equal_columns() {
    // Over a leap year, and in a year with a February of 28 days.
    for (first, february, days) in [((2027, 7), 7, 29), ((2026, 1), 1, 28)] {
        equal_columns(first, february, days);
    }
}

fn equal_columns(first: (i32, u8), february: usize, days: usize) {
    let mut calendar = empty(first);
    calendar.own = vec![birthday(1, "Emma", (2, 29)), birthday(2, "Opa", (2, 3))];
    assert_eq!(calendar.days(february).days.len(), days);
    for index in 0..12 {
        let sheet = calendar.days(index);
        let strip = strip(&calendar, index);
        let of_day = |day: usize| {
            let text = (day + 1).to_string();
            let mut lines = strip.lines.iter();
            let line = lines.find(|line| line.parts[0].text == text && line.anchor == 0.5);
            line.unwrap()
        };
        for (day, cell) in sheet.days.iter().enumerate() {
            let line = of_day(day);
            let column = MARGIN + (day as f32 + 0.5) * (297.0 - 2.0 * MARGIN) / 31.0;
            assert!((line.x - column).abs() < 1e-3);
            assert_eq!(line.y, of_day(0).y);
            let weekend = cell.weekday.number_days_from_monday() >= 5;
            let bold = weekend || cell.free || cell.marked;
            assert_eq!(line.parts[0].bold, bold, "{index} {day}");
            assert_eq!(line.parts[0].ink == "#ffc27a", cell.free);
        }
        let marked = sheet.days.iter().filter(|cell| cell.marked);
        let columns: Vec<f32> = marked.map(|c| of_day(usize::from(c.day) - 1).x).collect();
        let dots: Vec<f32> = strip.dots.iter().map(|dot| dot[0]).collect();
        assert_eq!(dots, columns);
        // With their radius they keep 8 mm from the edge of the sheet.
        assert!(strip.dots.iter().all(|dot| dot[1] + 0.7 <= 202.0));
        assert_eq!(dots.len(), if index == february { 2 } else { 0 });
    }
}

/// The user chose the numbers a little smaller than would just fit.
#[test]
fn weekday_and_dot_are_near_to_the_number() {
    let mut calendar = empty((2028, 1));
    calendar.own = vec![birthday(1, "Emma", (1, 21))];
    let strip = strip(&calendar, 0);
    let days: Vec<&Line> = strip.lines.iter().filter(|l| l.anchor == 0.5).collect();
    assert_eq!(days.len(), 2 * 31);
    let (weekday, number) = (days[40], days[41]);
    assert_eq!(
        (&*weekday.parts[0].text, &*number.parts[0].text),
        ("Fr", "21")
    );
    assert_eq!((weekday.parts[0].size, number.parts[0].size), (3.7, 6.0));
    // A digit of Lato is 0.72 times its size high.
    let above = number.y - 0.72 * 6.0 - weekday.y;
    assert!((2.3..=2.5).contains(&above), "{above}");
    let [x, y] = strip.dots[0];
    assert_eq!(x, number.x);
    assert!((y - number.y - 3.1).abs() < 0.001, "{y}");
}
