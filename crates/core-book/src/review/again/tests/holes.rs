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

const SOUP: &str = "Am Ende kam eine Wirtschaft, und dort gab es Suppe für alle.";

fn no_soup(_: &str, sentence: &str) -> bool {
    !sentence.contains("Suppe")
}

/// What comes of these answers and then always of the last, however often it is asked for.
fn and_so_on(of: &Rewriting, answers: &[&str], proves: fn(&str, &str) -> bool) -> Option<String> {
    let proof = |facts: &str, sentence: &str| {
        Ok(match proves(facts, sentence) {
            true => Proof::Stands,
            false => Proof::Fails("Davon steht nichts da.".into()),
        })
    };
    let last = std::iter::repeat(answers.last().unwrap());
    let all = answers.iter().chain(last).take(20);
    let models = Models::new(all.map(|a| Ok((*a).to_owned())).collect(), &proof);
    run(of, &models).unwrap()
}

/// Who tells something gets it, or learns that it did not work, but not their text cut short.
#[test]
fn a_part_of_the_old_text_without_the_wish_is_none() {
    let told = chapter();
    let now = text(&[START, PEAK, END]);
    let near_home = ["Heimdorf".to_owned()];
    let of = |wish| Rewriting {
        near_home: &near_home,
        ..of(&told, &now, Some(wish))
    };
    let soup = "Wir haben in der Wirtschaft Suppe gegessen";
    let (holed, part) = (text(&[START, PEAK, SOUP]), text(&[START, PEAK]));
    for wish in [
        soup,
        // What can not be in it, as it names a place near home.
        "In Heimdorf gab es Suppe",
        // Here the user wants more of it.
        "Die Suppe kam zu kurz",
        "mehr von der Suppe",
        "Nicht so steif. Am Ende gab es in der Wirtschaft Suppe.",
    ] {
        assert_eq!(and_so_on(&of(wish), &[&holed], no_soup), None, "{wish}");
    }
    // Nor if the writer itself leaves out what was refused.
    assert_eq!(and_so_on(&of(soup), &[&holed, &part], no_soup), None);
    // Nor does it take the place of a new one.
    let other = text(&[GOOD, SOUP]);
    let answer = and_so_on(&of(soup), &[&other], no_soup);
    assert_eq!(answer.as_deref(), Some(GOOD));
    let we = "Am Ende aßen wir in der Wirtschaft noch Kuchen.";
    let (new, old) = (text(&[GOOD, we]), text(&[START, PEAK, we]));
    let answer = and_so_on(&of(soup), &[&new, &old], no_soup);
    assert_eq!(answer.as_deref(), Some(GOOD));
}

/// So it is also if something else names a place near home.
#[test]
fn a_part_of_the_old_text_is_one_if_less_was_wished_for() {
    let now = text(&[START, PEAK, END]);
    let holed = &*text(&[START, RAIN]);
    let near_home = ["Heimdorf".to_owned()];
    for keyword in ["Gegenwind", "Abfahrt in Heimdorf, Gegenwind"] {
        let told = ChapterTold {
            facts: FACTS.replace("Gegenwind", keyword),
            ..told()
        };
        for wish in [
            "kürzer",
            "nur ein Satz",
            "ohne den Gipfel",
            "Kürzer und ohne Heimdorf",
            "Erwähne Heimdorf nicht",
            "Das war zu lang",
        ] {
            let of = Rewriting {
                near_home: &near_home,
                ..of(&told, &now, Some(wish))
            };
            let answer = and_so_on(&of, &[holed], honest);
            assert_eq!(answer.as_deref(), Some(START), "{wish}, {keyword}");
        }
    }
}

/// No list knows all words for it, so the writer is believed if nothing was refused.
#[test]
fn a_writer_may_leave_something_out() {
    let told = told();
    let now = text(&[START, PEAK, END]);
    let part = text(&[START, END]);
    for wish in [
        "kürzer",
        "küzer",
        "Das war zu lang",
        "Ich fand es zu lang",
        "Ich möchte es kürzer",
        "zu ausführlich",
        "nur das Wichtigste",
        "straffer",
        "Bitte zusammenfassen",
        "Gipfel rausnehmen",
        "Der letzte Satz war Quatsch",
        "Die Kehren waren mir egal, kürzer bitte",
    ] {
        let answer = and_so_on(&of(&told, &now, Some(wish)), &[&part], honest);
        assert_eq!(answer.as_ref(), Some(&part), "{wish}");
    }
    assert_eq!(and_so_on(&of(&told, &now, None), &[&part], honest), None);
}

/// "Fünf Tage im Sattel." is no chapter, whatever was wished for.
#[test]
fn a_word_or_two_are_no_text() {
    let told = chapter();
    for few in ["Es gab Eis.", "Eis – am Hafen – gut."] {
        let holed = &*text(&[few, SOUP]);
        for wish in ["kürzer", "Es gab Suppe"] {
            let answer = and_so_on(&of(&told, PLAIN, Some(wish)), &[holed], no_soup);
            assert_eq!(answer, None, "{wish}: {few}");
        }
    }
}
