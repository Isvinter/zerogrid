use super::*;

const SIZES: [f32; 5] = [26.0, 20.0, 14.0, 8.0, 5.0];

fn title(text: &str, w: f32, h: f32) -> Fitted {
    fitted(text, true, &SIZES, (w, h), 1.1)
}

#[test]
fn a_text_is_as_wide_as_its_letters() {
    assert_eq!(width("", false), 0.0);
    let (one, ten) = (width("n", false), width(&"n".repeat(10), false));
    assert!(one > 0.4 && one < 0.7, "{one}");
    assert!((ten - 10.0 * one).abs() < 1e-3);
    assert!(width("n", true) > one);
    assert!(width("M", false) > width("i", false));
}

#[test]
fn all_digits_are_equally_wide() {
    for bold in [false, true] {
        let widths = ('0'..='9').map(|digit| width(&digit.to_string(), bold));
        let widths: Vec<f32> = widths.collect();
        assert!(widths.iter().all(|w| *w == widths[0]), "{widths:?}");
    }
}

#[test]
fn what_lato_does_not_know_is_no_text_for_the_strip() {
    let is = |text: &str, expected: Option<&str>| {
        assert_eq!(printable(text).as_deref(), expected, "{text}");
    };
    is("Oma \u{1f382} wird 70", Some("Oma wird 70"));
    is("Emma\u{1f389}", Some("Emma"));
    is("\u{1f389}", None);
    is(" ", None);
    // A family joined of three, with signs between them that nobody sees.
    is("\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}", None);
    is("Geburtstag Оля", Some("Geburtstag Оля"));
    is("Zoë Łukasz Nguyễn Çağla", Some("Zoë Łukasz Nguyễn Çağla"));
    is("Geburtstag 小明", None);
    is("Jose\u{301}", Some("José"));
}

#[test]
fn a_title_is_as_large_as_its_room_allows() {
    let one = title("2028", 119.0, 75.0);
    assert_eq!((one.size, one.lines), (26.0, vec!["2028".to_owned()]));
    let two = title("Familie Muster", 119.0, 75.0);
    assert_eq!(two.size, 26.0);
    assert_eq!(two.lines, ["Familie", "Muster"]);
    // A word is not broken as long as it fits when smaller.
    let long = title("Familienjahrbuch", 72.0, 75.0);
    assert_eq!((long.size, long.lines.len()), (8.0, 1));
    assert_eq!(title("", 72.0, 75.0).lines, [""; 0]);
}

#[test]
fn a_title_never_leaves_its_room() {
    for text in [
        "M".repeat(200),
        "Mm nn ".repeat(13).trim().to_owned(),
        "Unser schönes Jahr ".repeat(60).trim().to_owned(),
        "W".to_owned(),
    ] {
        let Fitted {
            size,
            lines,
            cut_off,
        } = title(&text, 72.0, 75.0);
        assert!(!lines.is_empty());
        for line in &lines {
            assert!(width(line, true) * size <= 72.0, "{line} {size}");
        }
        assert!(lines.len() as f32 * size * 1.1 <= 75.0 + 0.1 * size);
        let whole = lines.concat().replace(' ', "");
        // What is cut short says so.
        assert_eq!(whole.ends_with('…'), cut_off);
        assert_eq!(whole == text.replace(' ', ""), !cut_off);
    }
}
