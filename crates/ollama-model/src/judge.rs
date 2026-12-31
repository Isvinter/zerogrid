use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use core_book::{Judge, Judgement, Kind, ModelError};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::client::{Chat, Fault, Said, Token};

const MARK_ORDER: &str = "Wie gut eignet sich dieses Foto für ein gedrucktes Tourenbuch? \
    1 = unbrauchbar, 5 = durchschnittlich, 9 = herausragend. \
    Antworte nur mit einer Ziffer von 1 bis 9.";
const MARK_QUESTION: &str = "Wie gut eignet sich dieses Foto für ein gedrucktes Tourenbuch?";
/// From score 0 to score 4.
const MARK_STEPS: [&str; 5] = [
    "unbrauchbar: verwackelt, verdeckt oder nichts zu erkennen",
    "schwach: flau, langweilig oder ungünstig aufgenommen",
    "durchschnittlich: ordentlich, aber nichts Besonderes",
    "gut: klares Motiv und angenehmes Licht",
    "herausragend: klares Motiv, gutes Licht, stimmiger Aufbau",
];
/// With other answers [`core_book::JUDGE_VERSION`] goes up.
const KIND_QUESTION: &str = "Was zeigt das Foto vor allem?";
const KINDS: [(Kind, &str, &str); 6] = [
    (
        Kind::Landscape,
        "Landschaft",
        "Berge, Wege, Wasser, Himmel; Menschen höchstens klein",
    ),
    (
        Kind::People,
        "Menschen",
        "Eine oder mehrere Personen als Motiv",
    ),
    (
        Kind::Lodging,
        "Unterkunft",
        "Hütte, Haus, Zelt oder deren Inneres",
    ),
    (
        Kind::Detail,
        "Detail",
        "Etwas aus der Nähe: Pflanze, Essen, Ausrüstung, Schild",
    ),
    (
        Kind::Unsuitable,
        "Ungeeignet",
        "Bildschirmfoto, abfotografierte Buchseite, Karte oder Urkunde, Werbung, Nacktheit \
         oder Intimes, Hautausschlag oder Wunde aus der Nähe; gehört in kein Fotobuch",
    ),
    (Kind::Other, "Sonstiges", "Nichts davon"),
];
const NO_MARK: Fault = Fault::Useless("it has no mark from 1 to 9");

fn kind_of(name: &str) -> Result<Kind, Fault> {
    let found = KINDS.iter().find(|(_, known, _)| *known == name);
    found
        .map(|(kind, ..)| *kind)
        .ok_or(Fault::Useless("it has no known kind"))
}

/// Just of these photos a model may refuse to say how good they are. It need not.
fn unsuitable() -> Judgement {
    Judgement::new(1.0, Kind::Unsuitable)
}

/// A model that writes and is asked for the kind and then for a digit.
pub(crate) struct Ordinary(pub Chat);

impl Judge for Ordinary {
    fn judge(&self, jpeg: &[u8]) -> Result<Judgement, ModelError> {
        let judged = self.kind(jpeg).and_then(|kind| match kind {
            Kind::Unsuitable => Ok(unsuitable()),
            kind => Ok(Judgement::new(self.mark(jpeg)?, kind)),
        });
        self.0.settle(judged)
    }
}

impl Ordinary {
    fn mark(&self, jpeg: &[u8]) -> Result<f32, Fault> {
        let more = json!({
            "temperature": 0,
            "max_tokens": 3,
            "reasoning_effort": "none",
            "logprobs": true,
            "top_logprobs": 20,
        });
        mark_of(&self.0.complete(MARK_ORDER, Some(jpeg), more)?).ok_or(NO_MARK)
    }

    fn kind(&self, jpeg: &[u8]) -> Result<Kind, Fault> {
        #[derive(Deserialize)]
        struct Answer {
            art: String,
        }

        let mut order = format!("{KIND_QUESTION}\n");
        for (_, name, what) in KINDS {
            order.push_str(&format!("- {name}: {what}\n"));
        }
        order.push_str("Antworte als JSON: {\"art\": \"…\"}");
        let more = json!({
            "temperature": 0,
            "max_tokens": 50,
            "reasoning_effort": "none",
            "response_format": {"type": "json_schema", "json_schema": {
                "name": "art",
                "strict": true,
                "schema": {
                    "type": "object",
                    "properties": {
                        "art": {"type": "string", "enum": KINDS.map(|(_, name, _)| name)},
                    },
                    "required": ["art"],
                    "additionalProperties": false,
                },
            }},
        });
        let said = self.0.complete(&order, Some(jpeg), more)?;
        let answer: Answer = serde_json::from_str(said.finished()?)
            .map_err(|_| Fault::Useless("it has no known kind"))?;
        kind_of(&answer.art)
    }
}

/// A digit from 1 to 9 that stands alone.
fn digit(text: &str) -> Option<u8> {
    let digit = text.trim().parse().ok()?;
    (1..=9).contains(&digit).then_some(digit)
}

/// The expected mark: the digits weighted by how likely the model found them.
fn mark_of(said: &Said) -> Option<f32> {
    // The first number as a whole, so that a 10 is not taken for a 1.
    let text = said.text();
    let number = text.trim_start_matches(|c: char| !c.is_ascii_digit());
    let end = number.find(|c: char| !c.is_ascii_digit());
    let written = digit(&number[..end.unwrap_or(number.len())])?;

    let is_digit = |token: &&Token| token.token.as_deref().and_then(digit).is_some();
    let token = said.tokens().find(is_digit);
    let (mut sum, mut all) = (0.0, 0.0);
    for top in token.iter().flat_map(|t| &t.top_logprobs).flatten() {
        if let (Some(token), Some(logprob)) = (&top.token, top.logprob)
            && let Some(digit) = digit(token)
        {
            let likely = logprob.exp();
            sum += f64::from(digit) * likely;
            all += likely;
        }
    }
    let mark = if all > 0.0 {
        (sum / all) as f32
    } else {
        f32::from(written)
    };
    (1.0..=9.0).contains(&mark).then_some(mark)
}

/// A model made for decisions, asked for both at once.
pub(crate) struct Decider(pub Chat);

impl Judge for Decider {
    fn judge(&self, jpeg: &[u8]) -> Result<Judgement, ModelError> {
        self.0.settle(self.decide(jpeg))
    }
}

#[derive(Deserialize)]
struct Decided {
    answers: Answers,
}

#[derive(Deserialize)]
struct Answers {
    /// Read only if it is needed.
    #[serde(default)]
    mark: Value,
    kind: Choice,
}

#[derive(Deserialize)]
struct Choice {
    choice: String,
}

impl Decider {
    fn decide(&self, jpeg: &[u8]) -> Result<Judgement, Fault> {
        let kinds: Map<String, Value> = KINDS
            .iter()
            .map(|(_, name, what)| (name.to_string(), json!(what)))
            .collect();
        let body = json!({
            "model": self.0.model,
            "state": "Ein Foto von einer Tour, für ein gedrucktes Buch.",
            "images": [STANDARD.encode(jpeg)],
            "questions": {
                "mark": {
                    "type": "score",
                    "instructions": MARK_QUESTION,
                    "criteria": MARK_STEPS,
                },
                "kind": {
                    "type": "choice",
                    "instructions": KIND_QUESTION,
                    "criteria": kinds,
                },
            },
        });
        let Decided { answers } = self.0.post("/v1/systemone", &body)?;
        let kind = kind_of(&answers.kind.choice)?;
        if kind == Kind::Unsuitable {
            return Ok(unsuitable());
        }
        let mark = (1.0 + 2.0 * answers.mark["score"].as_f64().ok_or(NO_MARK)?) as f32;
        if !(1.0..=9.0).contains(&mark) {
            return Err(NO_MARK);
        }
        Ok(Judgement::new(mark, kind))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{Reply, Server, always_thinks, says, sees, status};
    use crate::{Lack, Ollama, OllamaError};

    /// A server that gives `mark` when asked for the mark and `kind` for the kind.
    fn ordinary(mark: Value, kind: Value) -> Server {
        Server::ollama(sees(), move |request| {
            let kinds = request.body.get("response_format").is_some();
            Reply::from(if kinds { kind.clone() } else { mark.clone() })
        })
    }

    fn judge(server: &Server) -> Result<Judgement, ModelError> {
        let ollama = Ollama::at(&server.address()).unwrap();
        ollama.judge("m").unwrap().judge(b"jpeg")
    }

    fn hut() -> Value {
        says(r#"{"art": "Unterkunft"}"#)
    }

    /// An answer whose tokens come with the logarithms of these probabilities.
    fn likely(tokens: &[(&str, &[(&str, f64)])]) -> Value {
        let text: String = tokens.iter().map(|(token, _)| *token).collect();
        let content: Vec<Value> = tokens
            .iter()
            .map(|(token, top)| {
                let top: Vec<Value> = top
                    .iter()
                    .map(|(token, p)| json!({"token": token, "logprob": p.ln()}))
                    .collect();
                json!({"token": token, "logprob": -0.1, "top_logprobs": top})
            })
            .collect();
        let mut answer = says(&text);
        answer["choices"][0]["logprobs"] = json!({"content": content});
        answer
    }

    #[test]
    fn the_mark_is_what_the_model_expects() {
        let j = judge(&ordinary(
            likely(&[("7", &[("7", 0.5), ("8", 0.5)])]),
            hut(),
        ))
        .unwrap();
        assert!((j.mark - 7.5).abs() < 0.01);
        assert_eq!(j.kind, Kind::Lodging);
    }

    #[test]
    fn only_digits_of_the_scale_count_for_the_mark() {
        let top: &[(&str, f64)] = &[
            (" 7", 0.3),
            ("0", 0.2),
            ("8", 0.1),
            ("7", 0.1),
            ("Note", 0.1),
            ("10", 0.1),
        ];
        let mark = likely(&[("\n", &[("\n", 0.9), ("2", 0.1)]), (" 7", top)]);
        let j = judge(&ordinary(mark, hut())).unwrap();
        assert!((j.mark - 7.2).abs() < 0.01, "{}", j.mark);
    }

    #[test]
    fn a_mark_without_probabilities_is_the_digit() {
        let j = judge(&ordinary(says("7"), hut())).unwrap();
        assert_eq!(j.mark, 7.0);
        let j = judge(&ordinary(likely(&[(" 7", &[])]), hut())).unwrap();
        assert_eq!(j.mark, 7.0);
    }

    #[test]
    fn probabilities_that_say_nothing_leave_the_digit() {
        let mut mark = likely(&[("7", &[("8", 0.5)])]);
        let tops = [
            json!([{"token": "8", "logprob": null}, {"token": null, "logprob": -0.1}]),
            json!([{"token": "8", "logprob": -9999.0}]),
        ];
        for top in tops {
            mark["choices"][0]["logprobs"]["content"][0]["top_logprobs"] = top;
            let j = judge(&ordinary(mark.clone(), hut())).unwrap();
            assert_eq!(j.mark, 7.0);
        }
        // One odd entry does not spoil the others.
        mark["choices"][0]["logprobs"]["content"][0]["top_logprobs"] =
            json!([{"token": "9", "logprob": null}, {"token": "8", "logprob": -0.1}]);
        assert_eq!(judge(&ordinary(mark, hut())).unwrap().mark, 8.0);

        // Neither does a token without a text, before or instead of the digit.
        let mut mark = likely(&[("", &[]), ("7", &[("8", 0.5)])]);
        mark["choices"][0]["logprobs"]["content"][0]["token"] = json!(null);
        assert_eq!(judge(&ordinary(mark.clone(), hut())).unwrap().mark, 8.0);
        mark["choices"][0]["logprobs"]["content"][1]["token"] = json!(null);
        assert_eq!(judge(&ordinary(mark, hut())).unwrap().mark, 7.0);
    }

    #[test]
    fn what_is_no_mark_or_kind_is_no_answer() {
        for mark in ["0", "10", "77", "gut", ""] {
            let e = judge(&ordinary(says(mark), hut()));
            assert!(matches!(e, Err(ModelError::Answer(_))), "{mark}");
        }
        let ten = likely(&[("1", &[("1", 0.9)]), ("0", &[("0", 0.9)])]);
        let e = judge(&ordinary(ten, hut()));
        assert!(matches!(e, Err(ModelError::Answer(_))));
        for kind in [r#"{"art": "Brücke"}"#, "Unterkunft", "{}"] {
            let e = judge(&ordinary(says("7"), says(kind)));
            assert!(matches!(e, Err(ModelError::Answer(_))), "{kind}");
        }
    }

    #[test]
    fn an_ordinary_model_is_asked_for_the_kind_and_then_for_a_digit() {
        let server = ordinary(says("7"), hut());
        judge(&server).unwrap();
        let sent = server.sent("/v1/chat/completions");
        assert_eq!(sent.len(), 2);
        for request in &sent {
            assert_eq!(request["model"], "m:local");
            assert_eq!(request["temperature"], 0);
            assert_eq!(request["reasoning_effort"], "none");
            let picture = &request["messages"][0]["content"][1];
            assert_eq!(
                picture["image_url"]["url"],
                "data:image/jpeg;base64,anBlZw=="
            );
        }
        // First what it shows: that alone can keep a photo out.
        assert_eq!(
            sent[1]["messages"][0]["content"][0]["text"],
            "Wie gut eignet sich dieses Foto für ein gedrucktes Tourenbuch? 1 = unbrauchbar, \
             5 = durchschnittlich, 9 = herausragend. Antworte nur mit einer Ziffer von 1 bis 9."
        );
        assert_eq!(sent[1]["max_tokens"], 3);
        assert_eq!(sent[1]["logprobs"], true);
        assert_eq!(sent[1]["top_logprobs"], 20);
        assert_eq!(sent[0]["response_format"]["type"], "json_schema");
        let schema = &sent[0]["response_format"]["json_schema"]["schema"];
        assert_eq!(
            schema["properties"]["art"]["enum"],
            json!([
                "Landschaft",
                "Menschen",
                "Unterkunft",
                "Detail",
                "Ungeeignet",
                "Sonstiges"
            ])
        );
    }

    fn decider(score: Value, choice: &'static str) -> Server {
        let show = json!({"capabilities": ["decision", "vision"]});
        Server::ollama(show, move |_| {
            json!({"answers": {
                "mark": {"type": "score", "score": score, "probabilities": {"3": 1.0}},
                "kind": {"type": "choice", "choice": choice},
            }})
            .into()
        })
    }

    #[test]
    fn a_decision_model_is_asked_once_for_both() {
        let server = decider(json!(3.0), "Unterkunft");
        let j = judge(&server).unwrap();
        let sent = server.sent("/v1/systemone");
        // Two more asked what the model can do.
        let requests = server.requests() - 2;
        assert_eq!((j.mark, j.kind, requests), (7.0, Kind::Lodging, 1));
        assert_eq!(sent[0]["model"], "m:local");
        assert_eq!(sent[0]["images"], json!(["anBlZw=="]));
        assert_eq!(
            sent[0]["state"],
            "Ein Foto von einer Tour, für ein gedrucktes Buch."
        );
        let questions = &sent[0]["questions"];
        assert_eq!(questions["mark"]["type"], "score");
        assert_eq!(questions["mark"]["criteria"].as_array().unwrap().len(), 5);
        assert_eq!(questions["kind"]["type"], "choice");
        assert_eq!(questions["kind"]["criteria"].as_object().unwrap().len(), 6);
        assert_eq!(questions["kind"]["criteria"]["Ungeeignet"], UNSUITABLE);
    }

    const UNSUITABLE: &str = "Bildschirmfoto, abfotografierte Buchseite, Karte oder Urkunde, \
        Werbung, Nacktheit oder Intimes, Hautausschlag oder Wunde aus der Nähe; gehört in kein \
        Fotobuch";

    #[test]
    fn both_can_say_that_a_photo_is_unsuitable() {
        let server = ordinary(says("8"), says(r#"{"art": "Ungeeignet"}"#));
        let j = judge(&server).unwrap();
        assert_eq!(j.kind, Kind::Unsuitable);
        let asked = &server.sent("/v1/chat/completions")[0]["messages"][0]["content"][0]["text"];
        let line = format!("- Ungeeignet: {UNSUITABLE}\n- Sonstiges: Nichts davon\n");
        assert!(asked.as_str().unwrap().contains(&line), "{asked}");
        let j = judge(&decider(json!(3.0), "Ungeeignet")).unwrap();
        assert_eq!(j.kind, Kind::Unsuitable);
    }

    /// A model may well say nothing more of just these pictures.
    #[test]
    fn an_unsuitable_photo_needs_no_mark() {
        let unfit = says(r#"{"art": "Ungeeignet"}"#);
        let lowest = Judgement::new(1.0, Kind::Unsuitable);
        for mark in [says("Dazu sage ich nichts."), says(""), says("9")] {
            let server = ordinary(mark, unfit.clone());
            assert_eq!(judge(&server).unwrap(), lowest);
            assert_eq!(server.sent("/v1/chat/completions").len(), 1);
        }
        for mark in [json!(null), json!("keine"), json!(-3.0), json!(40.0)] {
            let j = judge(&decider(mark.clone(), "Ungeeignet"));
            assert_eq!(j.unwrap(), lowest, "{mark}");
            let e = judge(&decider(mark.clone(), "Landschaft"));
            assert!(matches!(e, Err(ModelError::Answer(_))), "{mark}");
        }
        let nothing = json!({"answers": {"kind": {"choice": "Ungeeignet"}}});
        let show = json!({"capabilities": ["decision", "vision"]});
        let server = Server::ollama(show, move |_| nothing.clone().into());
        assert_eq!(judge(&server).unwrap(), lowest);
    }

    #[test]
    fn a_decision_off_the_scale_is_no_answer() {
        for score in [json!(-0.1), json!(4.1), json!(null), json!("3")] {
            let e = judge(&decider(score.clone(), "Detail"));
            assert!(matches!(e, Err(ModelError::Answer(_))), "{score}");
        }
        let e = judge(&decider(json!(3.0), "Brücke"));
        assert!(matches!(e, Err(ModelError::Answer(_))));
    }

    fn refused(show: Value) -> OllamaError {
        let server = Server::ollama(show, |_| status(500));
        let ollama = Ollama::at(&server.address()).unwrap();
        ollama.judge("m").err().unwrap()
    }

    #[test]
    fn a_model_that_always_thinks_does_not_judge() {
        assert_eq!(lack(always_thinks()), Lack::AlwaysThinks);
    }

    #[test]
    fn a_model_that_cannot_see_does_not_judge() {
        let blind = json!({"capabilities": ["completion"]});
        assert_eq!(lack(blind), Lack::Seeing);
    }

    #[test]
    fn a_model_without_any_use_is_refused_as_such() {
        for can in [&["embedding"][..], &["embedding", "vision"], &["decision"]] {
            assert_eq!(lack(json!({"capabilities": can})), Lack::Anything);
        }
    }

    fn lack(show: Value) -> Lack {
        match refused(show) {
            OllamaError::Cannot { what, .. } => what,
            e => panic!("{e}"),
        }
    }

    #[test]
    fn a_judge_that_keeps_failing_on_the_kind_is_gone() {
        let server = Server::ollama(sees(), |request| {
            match request.body.get("response_format") {
                Some(_) => status(500),
                None => says("7").into(),
            }
        });
        let ollama = Ollama::at(&server.address()).unwrap();
        let judge = ollama.judge("m").unwrap();
        for _ in 0..2 {
            assert!(matches!(judge.judge(b"x"), Err(ModelError::Answer(_))));
        }
        assert!(matches!(judge.judge(b"x"), Err(ModelError::Gone(_))));
    }
}
