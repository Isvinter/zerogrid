//! A sentence that falls leaves a hole, and what stands behind it may tell of something else.

use super::*;

const FIRST: &str = "Mit dem Rad führte die Spur im Gegenwind auf den Beispielkogel.";
/// The facts have no five.
const SECOND: &str = "Fünf Wochen danach ging die Fahrt hinauf zur Musterspitze.";
const THIRD: &str = "Ein Gipfelkreuz und 300 Kehren prägten den Gipfel.";
const GOOD: &str = "Mit Gegenwind rollte das Rad zum Beispielkogel, und am Hafen wartete Eis.";

fn chapter() -> ChapterTold {
    ChapterTold {
        facts: format!("{FACTS}\n7. August: Musterspitze\nzu sehen: Gipfelkreuz"),
        ..told()
    }
}

/// The third sentence would speak of the first summit.
#[test]
fn a_text_with_a_hole_is_asked_for_again() {
    let told = chapter();
    let now = text(&[START, END]);
    let holed = text(&[FIRST, SECOND, THIRD]);
    for wish in [None, Some("fröhlicher"), Some("kürzer")] {
        let of_it = of(&told, &now, wish);
        let answer = again(&of_it, &[&holed, &now, GOOD], honest);
        assert_eq!(answer.text.as_deref(), Some(GOOD), "{wish:?}");
        // The next round knows the whole text and what fell.
        let order = &answer.orders[2];
        let voriger = order.split_once("Dein voriger Text: ").unwrap().1;
        assert!(voriger.starts_with(&format!("„{holed}“")), "{voriger}");
        assert!(
            voriger.contains(&format!("- „{SECOND}“ Einwand: ")),
            "{voriger}"
        );
        assert!(voriger.contains("keine Lücke"), "{voriger}");
        assert!(!voriger.contains("nicht zu prüfen"), "{voriger}");
    }
}

#[test]
fn at_the_end_the_one_with_the_fewest_holes_is_taken() {
    let told = chapter();
    let of_it = of(&told, PLAIN, None);
    let two = text(&[FIRST, SECOND, "Fünf Hütten lagen auch noch am Weg.", THIRD]);
    let one = text(&[GOOD, SECOND, "Der Hafen war das Ziel."]);
    let of_one = text(&[GOOD, "Der Hafen war das Ziel."]);
    for answers in [
        [&two, &two, &one, &two, &two, &two],
        [&one, &two, &two, &two, &two, &two],
    ] {
        let answer = again(&of_it, &answers.map(|answer| &**answer), honest);
        assert_eq!(answer.text.as_ref(), Some(&of_one));
    }
    // It is the same with what only a prover finds.
    let two = text(&[FIRST, RAIN, &RAIN.replace("leiser", "starker"), THIRD]);
    let one = text(&[GOOD, RAIN, "Der Hafen war das Ziel."]);
    let answer = again(&of_it, &[&one, &two, &two], honest);
    assert_eq!(answer.text.as_ref(), Some(&of_one));
    // Nor does a longer one count more that has its holes from both.
    let both = text(&[FIRST, SECOND, RAIN, THIRD]);
    let answer = again(&of_it, &[&both, &both, &one, &both, &both], honest);
    assert_eq!(answer.text, Some(of_one));
}

/// Else the first sentence alone would be the text, with two rounds to go.
#[test]
fn what_is_refused_at_the_end_is_written_again_too() {
    let told = chapter();
    let of_it = of(&told, PLAIN, None);
    let [cold, heavy] = ["kalter", "starker"].map(|how| RAIN.replace("leiser", how));
    let short = text(&[GOOD, RAIN, &cold, &heavy]);
    let whole = text(&[GOOD, "Der Hafen war das Ziel."]);
    let answer = again(&of_it, &[&short, &whole], honest);
    assert_eq!(answer.text, Some(whole));
    // Nothing tells of something else there, so it is no hole.
    assert!(!answer.orders[1].contains("keine Lücke"));
    let answer = again(&of_it, &[&*short; 3], honest);
    assert_eq!(answer.text.as_deref(), Some(GOOD));
    // What the fixed rules take there they have asked for twice themselves.
    let late = text(&[GOOD, SECOND]);
    let answer = again(&of_it, &[&late, &late], honest);
    assert_eq!(answer.text.as_deref(), Some(GOOD));
}

/// Whole is better, even if it is nearly the text of now.
#[test]
fn a_whole_text_is_taken_before_one_with_a_hole() {
    let told = chapter();
    let now = text(&[START, PEAK, END]);
    let nearly = text(&[START, PEAK, "Am Hafen gab es Eis."]);
    let holed = text(&[FIRST, SECOND, THIRD]);
    let answers = [&*holed, &holed, &nearly, &nearly, &nearly];
    let answer = again(&of(&told, &now, None), &answers, honest);
    assert_eq!(answer.text, Some(nearly));
}

/// What the wish tells is worth a hole, but not without another try.
#[test]
fn what_is_wished_for_comes_first() {
    let told = chapter();
    let wish = Some("Emma war am zweiten Tag auch dabei.");
    let emma = "Am zweiten Tag war Emma dabei.";
    let holed = text(&[FIRST, SECOND, emma]);
    let without = text(&[START, END]);
    let of_it = of(&told, PLAIN, wish);
    let answers = [
        &*holed, &holed, &without, &without, &without, &without, &without, &without,
    ];
    let answer = again(&of_it, &answers, honest);
    assert_eq!(answer.text, Some(text(&[FIRST, emma])));
    let good = text(&[GOOD, emma]);
    let answer = again(&of_it, &[&holed, &holed, &good], honest);
    assert_eq!(answer.text, Some(good));
}

/// Answers of no use end nothing while there is a round left.
#[test]
fn a_round_without_a_text_is_not_the_last() {
    let told = chapter();
    let now = text(&[START, END]);
    let holed = text(&[FIRST, SECOND, THIRD]);
    let of_it = of(&told, &now, None);
    let answer = again(&of_it, &[&holed, &now, &now, &now, GOOD], honest);
    assert_eq!(answer.text.as_deref(), Some(GOOD));
    // Each order behind one of them says what was wrong with it, also the first of a round.
    for order in &answer.orders[3..] {
        assert!(
            order.contains("Er ging nicht: Diesen Text gibt es schon"),
            "{order}"
        );
        assert!(order.contains("keine Lücke"), "{order}");
    }
    let answer = again(&of_it, &[&holed, &now, &now, &now, &now, &now], honest);
    assert_eq!(answer.text, Some(text(&[FIRST, THIRD])));
}

/// A sentence that nobody could read is no reason to stop either.
#[test]
fn a_sentence_that_was_not_read_leaves_a_hole() {
    let told = chapter();
    let proof = |_: &str, sentence: &str| match sentence.contains("Gipfelkreuz") {
        true => Err(ModelError::Answer("no".into())),
        false => Ok(Proof::Stands),
    };
    let holed = text(&[GOOD, THIRD, "Der Hafen war das Ziel."]);
    let answers = [&*holed, GOOD].map(|answer| Ok(answer.to_owned()));
    let models = Models::new(answers.into(), &proof);
    let made = run(&of(&told, PLAIN, None), &models).unwrap();
    assert_eq!(made.as_deref(), Some(GOOD));
    let order = &models.orders()[1];
    assert!(
        order.contains(&format!("- „{THIRD}“ Einwand: „Er hängt an")),
        "{order}"
    );
}

/// Who tells something gets it, or learns that it did not work, but not their text cut short.
#[test]
fn what_is_left_of_the_old_text_without_the_wish_is_none() {
    let told = chapter();
    let now = text(&[START, END]);
    let inn = "Am Ende kam eine Wirtschaft, und dort gab es Suppe für alle.";
    let refuses = |_: &str, sentence: &str| !sentence.contains("Suppe");
    let holed = &*text(&[START, inn]);
    let near_home = ["Heimdorf".to_owned()];
    for wish in [
        "Wir haben in der Wirtschaft Suppe gegessen",
        // What can not be in it, as it names a place near home.
        "In Heimdorf gab es Suppe",
    ] {
        let of_it = Rewriting {
            near_home: &near_home,
            ..of(&told, &now, Some(wish))
        };
        let answer = again(&of_it, &[holed; 3], refuses);
        assert_eq!(answer.text, None, "{wish}");
    }
    // Shorter is what was asked for here.
    let answer = again(&of(&told, &now, Some("kürzer")), &[holed; 3], refuses);
    assert_eq!(answer.text.as_deref(), Some(START));
    // And this is not the old text.
    let wish = Some("Wir haben in der Wirtschaft Suppe gegessen");
    let other = &*text(&[GOOD, inn]);
    let answer = again(&of(&told, &now, wish), &[other; 3], refuses);
    assert_eq!(answer.text.as_deref(), Some(GOOD));
}

/// "Fünf Tage im Sattel." is no chapter, whatever was wished for.
#[test]
fn a_word_or_two_are_no_text() {
    let told = chapter();
    let few = "Es gab Eis.";
    let refuses = |_: &str, sentence: &str| !sentence.contains("Suppe");
    let holed = &*text(&[few, "Später gab es am Hafen auch noch Suppe."]);
    for wish in ["kürzer", "Es gab Suppe"] {
        let answer = again(&of(&told, PLAIN, Some(wish)), &[holed; 3], refuses);
        assert_eq!(answer.text, None, "{wish}");
    }
}
