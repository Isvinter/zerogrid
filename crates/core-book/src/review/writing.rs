//! How a text finds its size: it becomes smaller first, then it is broken into lines or
//! cut short at a word, so that it ends in "…".

use crate::calendar::lettering::{Fitted, broken, width};

/// The size at which a text is one line at most `w` mm wide, from `most` down to
/// `least`; `None` if it is too long even then.
pub(super) fn size_of_line(
    text: &str,
    bold: bool,
    (most, least): (f32, f32),
    w: f32,
) -> Option<f32> {
    // Down to a tenth, so that nearly equal lines are equal.
    let fits = (w / width(text, bold).max(f32::EPSILON) * 10.0).floor() / 10.0;
    let size = fits.min(most);
    (size >= least).then_some(size)
}

/// A text in one line, cut short at the least size if need be.
pub(super) fn in_line(text: &str, bold: bool, sizes: (f32, f32), w: f32) -> (String, f32) {
    match size_of_line(text, bold, sizes, w) {
        Some(size) => (text.to_owned(), size),
        None => (cut_short(text, bold, w / sizes.1), sizes.1),
    }
}

/// A text in lines for a room `w` x `h` mm, at the first of `sizes` at which it fits. At
/// the last one long words may be broken, and what is still too much is cut short. A
/// line takes `pitch` times its size.
pub(super) fn in_lines(
    text: &str,
    bold: bool,
    sizes: &[f32],
    (w, h): (f32, f32),
    pitch: f32,
) -> Fitted {
    let most = |size: f32| ((h / (pitch * size)) as usize).max(1);
    for &size in sizes {
        let lines = broken(text, bold, w / size, false);
        if let Some(lines) = lines.filter(|lines| lines.len() <= most(size)) {
            return Fitted {
                size,
                lines,
                cut_off: false,
            };
        }
    }
    let size = sizes.last().copied().unwrap_or(1.0);
    let mut lines = broken(text, bold, w / size, true).unwrap_or_default();
    let cut_off = lines.len() > most(size);
    if cut_off {
        lines.truncate(most(size));
        if let Some(last) = lines.last_mut() {
            // Longer than its room by the sign, so that it is cut.
            *last = cut_short(&format!("{last} …"), bold, w / size);
        }
    }
    Fitted {
        size,
        lines,
        cut_off,
    }
}

/// Lines of the same text, in as many lines as it has, but of about the same length.
pub(super) fn balanced(text: &str, bold: bool, w: f32, fitted: Fitted) -> Fitted {
    let count = fitted.lines.len();
    if count < 2 || fitted.cut_off {
        return fitted;
    }
    let most = w / fitted.size;
    let mut narrower = (0..20).filter_map(|step| {
        let lines = broken(text, bold, most * (1.0 - 0.025 * step as f32), false)?;
        (lines.len() == count).then_some(lines)
    });
    match narrower.next_back() {
        Some(lines) => Fitted { lines, ..fitted },
        None => fitted,
    }
}

/// Values as "6 Touren · 312 km · 2.140 Hm" in at most three lines at most `w` mm wide,
/// broken only between two of them.
pub(super) fn values_in_lines(values: &str, bold: bool, size: f32, w: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for value in values.split(BETWEEN) {
        if let Some(line) = lines.last_mut() {
            let longer = format!("{line}{BETWEEN}{value}");
            if width(&longer, bold) * size <= w {
                *line = longer;
                continue;
            }
        }
        lines.push(value.to_owned());
    }
    if lines.len() > VALUE_LINES {
        lines.truncate(VALUE_LINES);
        if let Some(last) = lines.last_mut() {
            last.push_str(BETWEEN);
            last.push('…');
        }
    }
    let short = |line: String| match width(&line, bold) * size <= w {
        true => line,
        false => cut_short(&line, bold, w / size),
    };
    lines.into_iter().map(short).collect()
}

const VALUE_LINES: usize = 3;
/// Between values in a line.
pub(super) const BETWEEN: &str = " · ";

/// As many whole words as are at most `most` wide with "…" behind them, for a size of
/// 1; of a first word that is wider alone, its beginning.
fn cut_short(text: &str, bold: bool, most: f32) -> String {
    let fits = |text: &str| width(text, bold) + width("…", bold) <= most;
    let mut kept = String::new();
    for word in text.split_whitespace().filter(|word| *word != "…") {
        let longer = match kept.is_empty() {
            true => word.to_owned(),
            false => format!("{kept} {word}"),
        };
        if !fits(&longer) {
            break;
        }
        kept = longer;
    }
    if kept.is_empty() {
        for c in text.trim_start().chars() {
            kept.push(c);
            if !fits(&kept) {
                kept.pop();
                break;
            }
        }
    }
    let end = |c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':' | '·' | '–' | '-');
    format!("{}…", kept.trim_end_matches(end))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: &str = "Mit dem Rad von den Bergen bis hinunter an das große Meer";

    #[test]
    fn a_line_becomes_smaller_before_it_is_cut() {
        assert_eq!(
            in_line("Kurz", true, (9.0, 5.0), 80.0),
            ("Kurz".into(), 9.0)
        );
        let (text, size) = in_line(LONG, true, (9.0, 3.0), 120.0);
        assert_eq!(text, LONG);
        assert!(size < 9.0 && width(LONG, true) * size <= 120.0, "{size}");
        assert!(width(LONG, true) * (size + 0.11) > 120.0, "{size}");
        let (text, size) = in_line(LONG, false, (5.0, 4.0), 60.0);
        assert_eq!(size, 4.0);
        assert!(width(&text, false) * size <= 60.0);
        let kept = text.strip_suffix('…').unwrap();
        assert!(LONG.starts_with(&format!("{kept} ")), "{text}");
        // A word that is too long alone.
        let (text, _) = in_line(&"Donau".repeat(30), false, (5.0, 4.0), 40.0);
        assert!(text.starts_with("DonauDonau") && text.ends_with('…'));
        assert!(width(&text, false) * 4.0 <= 40.0);
        assert_eq!(in_line("", false, (5.0, 4.0), 40.0), (String::new(), 5.0));
    }

    #[test]
    fn lines_are_cut_at_a_word() {
        let whole = in_lines(LONG, false, &[5.0, 4.0], (60.0, 60.0), 1.5);
        assert_eq!((whole.size, whole.cut_off), (5.0, false));
        assert_eq!(whole.lines.join(" "), LONG);
        let short = in_lines(LONG, false, &[5.0, 4.0], (40.0, 13.0), 1.5);
        assert_eq!(
            (short.size, short.cut_off, short.lines.len()),
            (4.0, true, 2)
        );
        let text = short.lines.join(" ");
        let kept = text.strip_suffix('…').unwrap();
        assert!(LONG.starts_with(&format!("{kept} ")), "{text}");
        assert!(
            in_lines("", false, &[5.0], (60.0, 60.0), 1.5)
                .lines
                .is_empty()
        );
    }

    #[test]
    fn balanced_lines_have_the_same_words_and_no_lonely_one() {
        let text = "Mit dem Rad ans große Meer";
        let fitted = in_lines(text, true, &[9.0], (110.0, 60.0), 1.1);
        assert_eq!(fitted.lines, ["Mit dem Rad ans große", "Meer"]);
        let lines = balanced(text, true, 110.0, fitted).lines;
        assert_eq!(lines, ["Mit dem Rad", "ans große Meer"]);
    }

    #[test]
    fn values_are_broken_only_between_them() {
        let values = "12 Touren · 1.234 km · 12.340 Hm · 2 Flüge · 1:12 h";
        for w in [50.0, 76.0, 200.0] {
            let lines = values_in_lines(values, true, 4.4, w);
            assert_eq!(lines.join(BETWEEN), values);
            assert!(lines.iter().all(|line| width(line, true) * 4.4 <= w), "{w}");
        }
        assert_eq!(values_in_lines(values, true, 4.4, 76.0).len(), 2);
        let many = [values; 9].join(BETWEEN);
        let lines = values_in_lines(&many, true, 4.4, 76.0);
        assert_eq!(lines.len(), 3);
        assert!(lines[2].ends_with('…') && width(&lines[2], true) * 4.4 <= 76.0);
    }
}
