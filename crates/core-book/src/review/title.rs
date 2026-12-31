//! How a title that is too long for a line is set in several.

use std::cell::OnceCell;

use super::writing::{in_lines, size_of_line};
use crate::calendar::lettering::{Fitted, LATO, width};
use crate::render::syllables;

/// The fewest letters of a broken word on a line.
const LEAST_LETTERS: usize = 3;

/// They stay with their number.
const UNITS: [&str; 5] = ["m", "km", "Hm", "h", "min"];

/// Where lines may end beside the blanks.
#[derive(Clone, Copy, PartialEq)]
enum Breaks {
    None,
    /// Behind the hyphens a word has.
    Hyphens,
    /// Also between the syllables of a word, with a hyphen.
    Syllables,
    /// The same between any letters, for a word nobody knows the syllables of.
    Letters,
}

/// The sizes of a title, and how far below the first line the second one is.
pub(super) struct Sizes<'a> {
    /// The largest and the smallest one for a single line.
    pub(super) one: (f32, f32),
    /// Those for several lines, going down.
    pub(super) lines: &'a [f32],
    /// As far down as this a word stays whole.
    pub(super) whole: f32,
    /// Times the size.
    pub(super) pitch: f32,
}

/// A bold title in a room `w` x `h` mm: in a line if it can be, else in balanced lines.
/// Before it becomes smaller than `whole`, long words are broken: at a hyphen they have
/// if that is enough, else between syllables. At last it is cut short.
pub(super) fn title(text: &str, sizes: &Sizes, (w, h): (f32, f32)) -> Fitted {
    let fitted = |size, lines| Fitted {
        size,
        lines,
        cut_off: false,
    };
    if text.is_empty() {
        return fitted(sizes.one.0, Vec::new());
    }
    if let Some(size) = size_of_line(text, true, sizes.one, w) {
        return fitted(size, vec![text.to_owned()]);
    }
    let parts = Parts::of(text);
    let with = |breaks: Breaks| move |size: &f32| (*size, breaks);
    let large = sizes.lines.iter().filter(|size| **size >= sizes.whole);
    let small = sizes.lines.iter().filter(|size| **size <= sizes.whole);
    let smallest = &sizes.lines[sizes.lines.len().saturating_sub(1)..];
    let whole = large.clone().map(with(Breaks::None));
    let at_hyphens = large.map(with(Breaks::Hyphens));
    let within = small.map(with(Breaks::Syllables));
    let anywhere = smallest.iter().map(with(Breaks::Letters));
    let mut ways = whole.chain(at_hyphens).chain(within).chain(anywhere);
    let found = ways.find_map(|(size, breaks)| {
        let most = ((h / (sizes.pitch * size)) as usize).max(1);
        let lines = parts.balanced(w / size, most, breaks)?;
        Some(fitted(size, lines))
    });
    found.unwrap_or_else(|| in_lines(text, true, smallest, (w, h), sizes.pitch))
}

/// A title in what is between its blanks and hyphens.
struct Parts(Vec<Part>);

struct Part {
    /// With the hyphen it ends with.
    text: String,
    /// Whether it follows a hyphen, not a blank.
    joined: bool,
    /// Asked for only if the part is too long.
    syllables: OnceCell<Vec<String>>,
}

impl Parts {
    fn of(text: &str) -> Parts {
        let mut words: Vec<String> = Vec::new();
        for word in text.split_whitespace() {
            match words
                .last_mut()
                .filter(|last| UNITS.contains(&word) && is_number(last))
            {
                Some(number) => *number = format!("{number} {word}"),
                None => words.push(word.to_owned()),
            }
        }
        let words = words.iter().flat_map(|word| {
            let parts = word.split_inclusive('-').enumerate();
            parts.map(|(at, part)| Part {
                text: part.to_owned(),
                joined: at > 0,
                syllables: OnceCell::new(),
            })
        });
        Parts(words.collect())
    }

    /// As few lines as a width needs, but of about the same length. `None` if they are
    /// more than `count`.
    fn balanced(&self, most: f32, count: usize, breaks: Breaks) -> Option<Vec<String>> {
        let hyphens = |lines: &[String]| lines.iter().filter(|l| l.ends_with('-')).count();
        let widest = self
            .lines(most, breaks)
            .filter(|lines| lines.len() <= count)?;
        let steps = (1..20).map(|step| most * (1.0 - 0.025 * step as f32));
        let narrower = steps.map_while(|most| {
            let lines = self.lines(most, breaks)?;
            // Not at the cost of another broken word.
            let same = lines.len() == widest.len() && hyphens(&lines) <= hyphens(&widest);
            same.then_some(lines)
        });
        Some(narrower.last().unwrap_or(widest))
    }

    /// Lines at most `most` wide, for a size of 1. `None` if a word is wider and may not
    /// be broken.
    fn lines(&self, most: f32, breaks: Breaks) -> Option<Vec<String>> {
        let fits = |text: &str| width(text, true) <= most;
        let mut lines: Vec<String> = Vec::new();
        let mut rest = &self.0[..];
        while let Some(first) = rest.first() {
            let joined = rest[1..].iter().take_while(|part| part.joined).count();
            let count = match breaks {
                Breaks::None => 1 + joined,
                _ => 1,
            };
            let (parts, others) = rest.split_at(count);
            rest = others;
            let text: String = parts.iter().map(|part| &*part.text).collect();
            if let Some(line) = lines.last_mut() {
                let blank = if first.joined { "" } else { " " };
                let longer = format!("{line}{blank}{text}");
                if fits(&longer) {
                    *line = longer;
                    continue;
                }
            }
            if fits(&text) {
                lines.push(text);
                continue;
            }
            lines.extend(match breaks {
                Breaks::None | Breaks::Hyphens => return None,
                Breaks::Syllables => {
                    let syllables = first.syllables.get_or_init(|| syllables(&LATO, &text));
                    broken(syllables, fits)?
                }
                Breaks::Letters => {
                    let letters: Vec<String> = text.chars().map(String::from).collect();
                    broken(&letters, fits)?
                }
            });
        }
        Some(lines)
    }
}

/// "2.504"
fn is_number(word: &str) -> bool {
    word.ends_with(|c: char| c.is_ascii_digit()) && !word.contains(char::is_alphabetic)
}

/// A word in lines that end with a hyphen between two of its pieces, each as long as it
/// can be. `None` if it cannot be done.
fn broken(mut pieces: &[String], fits: impl Fn(&str) -> bool) -> Option<Vec<String>> {
    let letters = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).count();
    let mut lines = Vec::new();
    loop {
        let rest = pieces.concat();
        if fits(&rest) {
            lines.push(rest);
            return Some(lines);
        }
        let mut left = letters(&rest);
        let mut start = String::new();
        let mut longest = None;
        for (at, piece) in pieces.iter().enumerate() {
            start.push_str(piece);
            left -= letters(piece);
            let line = format!("{start}-");
            if left < LEAST_LETTERS || !fits(&line) {
                break;
            }
            if letters(&start) >= LEAST_LETTERS {
                longest = Some((line, at + 1));
            }
        }
        let (line, count) = longest?;
        lines.push(line);
        pieces = &pieces[count..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: Sizes = Sizes {
        one: (34.0, 10.0),
        lines: &[16.0, 13.0, 10.0, 8.0, 5.0],
        whole: 10.0,
        pitch: 1.15,
    };

    fn set(text: &str) -> (f32, Vec<String>) {
        let Fitted {
            size,
            lines,
            cut_off,
        } = title(text, &SIZES, (68.0, 90.0));
        assert!(!cut_off);
        assert!(lines.iter().all(|line| width(line, true) * size <= 68.0));
        (size, lines)
    }

    #[test]
    fn a_word_stays_whole_as_long_as_it_can() {
        assert_eq!(set("Klettern").1, ["Klettern"]);
        let (size, lines) = set("Unterwegs von Januar bis Dezember");
        assert!(size > 10.0, "{size}");
        assert_eq!(lines.join(" "), "Unterwegs von Januar bis Dezember");
        assert_eq!(set("").1, [""; 0]);
    }

    #[test]
    fn a_hyphen_is_the_first_place_to_break() {
        let (size, lines) = set("Skitouren-Wochenenden");
        assert!(size >= 10.0, "{size}");
        assert_eq!(lines, ["Skitouren-", "Wochenenden"]);
        // Only where there is need.
        let (_, lines) = set("Unsere Rad-Tour zum See");
        assert!(lines.iter().any(|line| line.contains("Rad-Tour")));
    }

    #[test]
    fn a_long_word_is_broken_with_a_hyphen_before_it_becomes_small() {
        for (text, expected) in [
            ("Familienabenteuer", vec!["Familien-", "abenteuer"]),
            (
                "Sommerferien-Hüttenwanderungen",
                vec!["Sommerferien-", "Hüttenwande-", "rungen"],
            ),
        ] {
            let (size, lines) = set(text);
            assert_eq!(size, 10.0, "{text}");
            assert_eq!(lines, expected);
        }
        let (size, lines) = set("Weltumrundungsvorbereitungen");
        assert_eq!(size, 10.0);
        assert!(lines.iter().rev().skip(1).all(|line| line.ends_with('-')));
        assert!(lines.iter().all(|line| line.chars().count() > 3));
        assert_eq!(
            lines.concat().replace('-', ""),
            "Weltumrundungsvorbereitungen"
        );
    }

    #[test]
    fn a_number_stays_with_its_unit() {
        for text in [
            "Vom Tal zum Beispiel 2.504 m und zurück",
            "Beispielspitze 2.504 m",
            "Hinauf über 1.200 Hm nach oben",
            "Ganze 88 km bis nach Hause",
        ] {
            let at = text.find(|c: char| c.is_ascii_digit()).unwrap();
            let number: Vec<&str> = text[at..].split(' ').take(2).collect();
            let number = number.join(" ");
            for w in [30.0, 40.0, 50.0, 68.0] {
                let lines = title(text, &SIZES, (w, 90.0)).lines;
                assert!(lines.iter().any(|l| l.contains(&number)), "{w}: {lines:?}");
            }
        }
    }

    #[test]
    fn a_word_without_syllables_is_broken_with_a_hyphen_too() {
        let word = "X".repeat(40);
        let (size, lines) = set(&word);
        assert_eq!(size, 5.0);
        assert!(lines.len() > 1 && lines[0].ends_with('-'), "{lines:?}");
        assert_eq!(lines.concat().replace('-', ""), word);
    }

    #[test]
    fn a_title_without_end_is_cut_short() {
        let text = "Weltumrundungsvorbereitungen ".repeat(40);
        let cut = title(text.trim(), &SIZES, (68.0, 90.0));
        assert!(cut.cut_off && cut.lines.last().unwrap().ends_with('…'));
    }
}
