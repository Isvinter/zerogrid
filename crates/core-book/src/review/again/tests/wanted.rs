//! What a wish tells gets into the text.

use super::*;

const INN: &str =
    "Schreib, dass wir am letzten Abend in der Wirtschaft „Zum Goldenen Anker“ saßen.";
const WE: &str = "Am letzten Abend saßen wir in der Wirtschaft „Zum Goldenen Anker“.";
const EVENING: &str = "Der letzte Abend klang in der Wirtschaft „Zum Goldenen Anker“ aus.";
const HOW: &str = "Aus „wir saßen am Abend in …“ wird „der Abend klang in … aus“";
const LACKS: &str = "Es fehlt, was der Wunsch erzählt";

#[test]
fn what_a_wish_tells_with_we_is_told_without() {
    let told = told();
    let good = text(&[START, EVENING]);
    let bad = text(&[START, WE]);
    let of_it = of(&told, PLAIN, Some(INN));
    // Twice is too often for a text that has only to keep the rules.
    let answer = again(&of_it, &[&bad, &bad, &good], honest);
    assert_eq!(answer.text, Some(good));
    let order = &answer.orders[0];
    assert!(order.contains("Was er von diesen Tagen erzählt, muss im neuen Text vorkommen"));
    assert!(order.contains(HOW), "{order}");
    let back = answer.orders[1].split_once("Er ging nicht: ").unwrap().1;
    assert!(
        back.contains("Schreibe ohne „wir“") && back.contains(HOW),
        "{back}"
    );
    // Who does not say "wir" learns nothing of it.
    let of_it = of(&told, PLAIN, Some("Emma war am zweiten Tag auch dabei."));
    let good = text(&[START, "Am zweiten Tag war auch Emma dabei."]);
    let bad = text(&[START, "Am zweiten Tag waren wir mit Emma dort."]);
    let answer = again(&of_it, &[&bad, &good], honest);
    assert_eq!(answer.text, Some(good));
    assert!(answer.orders.iter().all(|order| !order.contains(HOW)));
}

#[test]
fn a_text_without_it_is_asked_for_again() {
    let told = told();
    let good = text(&[START, EVENING]);
    let old = text(&[START, END]);
    let of_it = of(&told, PLAIN, Some(INN));
    let answer = again(&of_it, &[&old, &good], honest);
    assert_eq!(answer.text, Some(good.clone()));
    assert!(answer.orders[1].contains(LACKS), "{}", answer.orders[1]);
    // One evening alone is not that one.
    let evening = text(&[START, "Am Abend war das Eis geschafft."]);
    let answer = again(&of_it, &[&evening, &good], honest);
    assert_eq!(answer.text, Some(good.clone()));
    // Once more in a round of its own, and then it is the best there is.
    let answer = again(&of_it, &[&*old; 6], honest);
    assert_eq!(answer.text, Some(old.clone()));
    assert!(answer.orders[3].contains("Dein voriger Text"));
    assert!(answer.orders[3].contains(LACKS), "{}", answer.orders[3]);
    let answer = again(&of_it, &[&old, &old, &old, &good], honest);
    assert_eq!(answer.text, Some(good));
    // A wish that tells nothing lacks nothing.
    for wish in ["kürzer", "mehr vom Essen", "ohne den Regen"] {
        let answer = again(&of(&told, PLAIN, Some(wish)), &[&old], honest);
        assert_eq!(answer.text, Some(old.clone()), "{wish}");
        assert!(!answer.orders[0].contains("muss im neuen Text vorkommen"));
    }
}

/// In all rounds, as the one with it has a hole.
#[test]
fn among_texts_that_pass_the_one_with_it_is_taken() {
    let told = told();
    let of_it = of(&told, PLAIN, Some(INN));
    let old = &*text(&[START, PEAK, END]);
    // With rain the first has something wrong; the others have all but the wish.
    let first = &*text(&[START, EVENING, RAIN]);
    let answer = again(&of_it, &[first, old, old, old, old, old, old], honest);
    assert_eq!(answer.text, Some(text(&[START, EVENING])));
    // So it is with what the fixed rules leave of two.
    let wrong = END.replace("300", "310");
    let first = &*text(&[EVENING, START, &wrong]);
    let second = &*text(&[START, PEAK, &wrong]);
    let answer = again(
        &of_it,
        &[first, second, second, first, first, second],
        honest,
    );
    assert_eq!(answer.text, Some(text(&[EVENING, START])));
}

/// A text that passes but has lost the wish is worth less than what is left of one that has it.
#[test]
fn what_is_left_with_it_is_taken_before_a_whole_text_without() {
    let told = told();
    let of_it = of(&told, PLAIN, Some(INN));
    let wrong = END.replace("300", "310");
    let first = &*text(&[START, EVENING, &wrong]);
    let old = &*text(&[START, PEAK, END]);
    let mut answers = [old; 9];
    answers[0] = first;
    let answer = again(&of_it, &answers, honest);
    assert_eq!(answer.text, Some(text(&[START, EVENING])));
    // Nor is one with a worn phrase worth less than it, and that one is whole.
    let worn = text(&[START, EVENING, "Auf dem Programm standen 300 Kehren."]);
    let answer = again(&of_it, &[&worn, old, old], honest);
    assert_eq!(answer.text, Some(worn));
}

#[test]
fn shorter_is_not_broken() {
    let told = told();
    let whole = "weniger Sätze, aber jeden ganz und mit einem Verb";
    for (wish, has) in [
        ("kürzer", true),
        ("Bitte knapper", true),
        ("höchstens 2 Sätze", true),
        ("mehr vom Eis", false),
    ] {
        let good = text(&[START, END]);
        let answer = again(&of(&told, PLAIN, Some(wish)), &[&good], honest);
        assert_eq!(answer.orders[0].contains(whole), has, "{wish}");
    }
}

/// For the trial: what was written, and what was said against it.
#[test]
fn each_attempt_can_be_read_later() {
    let told = told();
    let bad = text(&[START, WE]);
    let rain = text(&[START, EVENING, RAIN]);
    let good = text(&[START, EVENING]);
    let proof = |facts: &str, sentence: &str| match honest(facts, sentence) {
        true => Ok(Proof::Stands),
        false => Ok(Proof::Fails("Davon steht nichts da.".into())),
    };
    let answers = [&bad, &rain, &good].map(|answer| Ok(answer.clone()));
    let models = Models::new(answers.into(), &proof);
    let (pen, eye) = (Pen(&models), Eye(&models));
    let writers = ReviewWriters {
        writer: Some(&pen),
        prover: Some(&eye),
    };
    let of_it = of(&told, PLAIN, Some(INN));
    let made = rewrite_chapter_in_steps(&of_it, &writers, &AtomicBool::new(false));
    let (text, attempts) = made.unwrap();
    assert_eq!(text.as_ref(), Some(&good));
    let seen: Vec<_> = attempts.iter().map(|a| (a.read, &a.text)).collect();
    let all = [
        (false, &bad),
        (false, &rain),
        (true, &rain),
        (false, &good),
        (true, &good),
    ];
    assert_eq!(seen, all);
    assert!(attempts[0].against[0].contains("Schreibe ohne „wir“"));
    let fallen = format!("„{RAIN}“ Davon steht nichts da.");
    assert_eq!(attempts[2].against, [fallen]);
    for passed in [1, 3, 4] {
        assert!(attempts[passed].against.is_empty());
    }
}
