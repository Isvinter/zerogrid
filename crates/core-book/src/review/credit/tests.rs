use super::*;
use crate::calendar::lettering::width;

fn told(lines: &[Line]) -> String {
    let lines = lines.iter().map(|line| line.parts[0].text.as_str());
    lines.collect::<Vec<_>>().join(" ")
}

/// Without the signs between two sources, which a new line stands for.
fn words(text: &str) -> Vec<&str> {
    text.split_whitespace()
        .filter(|word| *word != "·")
        .collect()
}

#[test]
fn a_short_credit_is_one_small_line() {
    let lines = lines("© Karte\u{200b} · Höhen: Amt");
    let [line] = &lines[..] else { panic!() };
    let part = &line.parts[0];
    // 5.5 pt.
    assert_eq!(
        (part.text.as_str(), part.size),
        ("© Karte · Höhen: Amt", 1.94)
    );
    let room = room_of(&lines).unwrap();
    assert!(
        room.y > 202.0 && room.y + room.h < 208.0,
        "{} {}",
        room.y,
        room.h
    );
    assert!(super::lines(" ").is_empty() && room_of(&[]).is_none());
}

#[test]
fn a_long_credit_gets_more_lines_and_is_never_cut() {
    let mut most = 0;
    for count in 1..60 {
        let sources = (0..count).map(|n| format!("© Amt {n} für Karten und Höhen"));
        let text = sources.collect::<Vec<_>>().join(" · ");
        let lines = lines(&text);
        assert_eq!(words(&told(&lines)), words(&text), "{count}");
        let size = lines[0].parts[0].size;
        // At least 4.5 pt, and smaller only if two lines are not enough.
        assert!((1.587..=1.94).contains(&size) && (lines.len() > 1 || size == 1.94));
        for line in &lines {
            let part = &line.parts[0];
            assert!(part.size == size && size * width(&part.text, false) <= 281.0);
        }
        for two in lines.windows(2) {
            assert!(two[1].y - two[0].y >= 1.15 * size);
        }
        let room = room_of(&lines).unwrap();
        assert!(room.y + room.h < 208.5);
        // Up to three lines are below the windows.
        assert!(lines.len() > 3 || room.y > 202.0, "{count} {}", room.y);
        most = most.max(lines.len());
    }
    assert!(most > 3, "{most}");
}

#[test]
fn an_endless_word_goes_on_in_the_next_line() {
    let text = "https://example.org/".repeat(40);
    let lines = lines(&text);
    assert!(lines.len() > 1 && told(&lines).replace(' ', "") == text);
}
