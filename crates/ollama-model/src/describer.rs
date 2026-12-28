use core_book::{Describer, Description, ModelError, Shows, tidy_description};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::{Chat, Fault};

const KINDS: [(Shows, &str); 6] = [
    (
        Shows::Landscape,
        "Berge, Wege, Wasser, Himmel; Menschen höchstens klein",
    ),
    (Shows::People, "eine oder mehrere Personen als Motiv"),
    (
        Shows::Lodging,
        "Hütte, Zelt oder Haus zum Übernachten oder Einkehren, auch innen",
    ),
    (
        Shows::Building,
        "anderes Gebäude, Kirche, Tempel, Brücke, Straße, Ort",
    ),
    (
        Shows::Detail,
        "etwas aus der Nähe, etwa Pflanze, Tier, Essen, Ausrüstung, Schild",
    ),
    (Shows::Other, "nichts davon"),
];

fn order() -> String {
    let kinds = KINDS.map(|(shows, what)| format!("{}: {what}.", shows.german()));
    format!(
        "Du ordnest ein Foto von einer Tour oder Reise ein, damit man es später mit \
         Stichwörtern wiederfindet.\n\
         - art: was das Foto vor allem zeigt. {}\n\
         - personen: wie viele Menschen deutlich zu sehen sind.\n\
         - stichworte: 4 bis 8 deutsche Hauptwörter in der Einzahl für das, was wirklich zu \
         sehen ist, das Wichtigste zuerst. Keine Gefühle, keine Vermutungen, keine Ortsnamen, \
         keine Namen von Personen.\n\
         - satz: ein kurzer sachlicher deutscher Satz, höchstens 15 Wörter, der beschreibt, was \
         zu sehen ist.",
        kinds.join(" ")
    )
}

fn form() -> Value {
    json!({"type": "json_schema", "json_schema": {
        "name": "foto",
        "strict": true,
        "schema": {
            "type": "object",
            "properties": {
                "art": {"type": "string", "enum": KINDS.map(|(shows, _)| shows.german())},
                "personen": {"type": "integer", "minimum": 0},
                "stichworte": {
                    "type": "array",
                    "items": {"type": "string"},
                    "minItems": 1,
                    "maxItems": 8,
                },
                "satz": {"type": "string"},
            },
            "required": ["art", "personen", "stichworte", "satz"],
            "additionalProperties": false,
        },
    }})
}

/// A model that sees and writes.
pub(crate) struct Labeller {
    pub chat: Chat,
    /// As the user knows it.
    pub model: String,
    /// The level of thinking of a model that cannot do without.
    pub level: Option<String>,
}

impl Describer for Labeller {
    fn describe(&self, jpeg: &[u8]) -> Result<Description, ModelError> {
        self.chat.settle(self.description(jpeg))
    }

    fn model(&self) -> &str {
        &self.model
    }
}

impl Labeller {
    fn description(&self, jpeg: &[u8]) -> Result<Description, Fault> {
        #[derive(Deserialize)]
        struct Answer {
            art: String,
            // Any number is read: one beyond reason must not cost the rest.
            personen: f64,
            stichworte: Vec<String>,
            satz: String,
        }

        // Thoughts count as tokens too.
        let (effort, room) = match &self.level {
            Some(level) => (level.as_str(), 3000),
            None => ("none", 250),
        };
        let more = json!({
            "temperature": 0,
            "max_tokens": room,
            "reasoning_effort": effort,
            "response_format": form(),
        });
        let said = self.chat.complete(&order(), Some(jpeg), more)?;
        let answer: Answer = serde_json::from_str(said.finished()?)
            .map_err(|_| Fault::Useless("it does not describe a photo"))?;
        let kind = KINDS.iter().find(|(s, _)| s.german() == answer.art);
        let (shows, _) = kind.ok_or(Fault::Useless("it has no known kind"))?;
        tidy_description(Description {
            shows: *shows,
            people: answer.personen as u32,
            words: answer.stichworte,
            sentence: answer.satz,
        })
        .ok_or(Fault::Useless("it has no words to find the photo by"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{Nobody, Reply, Server, always_thinks, says, sees, status};
    use crate::{Lack, Ollama, OllamaError};

    const GOOD: &str = r#"{"art": "Bauwerk", "personen": 2,
        "stichworte": ["der Tempel", "Treppe", "Tempel"], "satz": "Zwei Menschen vor einem Tempel."}"#;

    /// What is sent for a photo, and what comes of the reply.
    fn described(show: Value, reply: Value) -> (Value, Result<Description, ModelError>) {
        let server = Server::ollama(show, move |_| reply.clone().into());
        let ollama = Ollama::at(&server.address()).unwrap();
        let description = ollama.describer("m").unwrap().describe(b"jpeg");
        (server.sent("/v1/chat/completions").remove(0), description)
    }

    #[test]
    fn a_photo_is_described_in_one_request() {
        let (sent, description) = described(sees(), says(GOOD));
        assert_eq!(
            description.unwrap(),
            Description {
                shows: Shows::Building,
                people: 2,
                words: vec!["Tempel".into(), "Treppe".into()],
                sentence: "Zwei Menschen vor einem Tempel.".into(),
            }
        );
        assert_eq!(sent["model"], "m:local");
        assert_eq!(sent["temperature"], 0);
        assert_eq!(sent["max_tokens"], 250);
        assert_eq!(sent["reasoning_effort"], "none");
        let asked = &sent["response_format"]["json_schema"]["schema"]["properties"];
        assert_eq!(asked["art"]["enum"][3], "Bauwerk");
        let content = &sent["messages"][0]["content"];
        let order = content[0]["text"].as_str().unwrap();
        assert!(order.contains("nichts davon.\n- personen: wie viele"));
        let url = &content[1]["image_url"]["url"];
        assert_eq!(url, "data:image/jpeg;base64,anBlZw==");
    }

    #[test]
    fn the_model_is_called_as_the_user_knows_it() {
        let server = Server::ollama(sees(), |_| status(500));
        let ollama = Ollama::at(&server.address()).unwrap();
        assert_eq!(ollama.describer("m:7b").unwrap().model(), "m:7b");
    }

    #[test]
    fn a_model_that_always_thinks_gets_room_for_it() {
        let (sent, description) = described(always_thinks(), says(GOOD));
        assert!(description.is_ok());
        assert_eq!(sent["reasoning_effort"], "low");
        assert_eq!(sent["max_tokens"], 3000);
    }

    #[test]
    fn numbers_of_people_beyond_reason_are_kept_within_it() {
        for (people, kept) in [("100000000000000000000", 99), ("-1", 0), ("3.0", 3)] {
            let answer = GOOD.replace("\"personen\": 2", &format!("\"personen\": {people}"));
            let (_, description) = described(sees(), says(&answer));
            assert_eq!(description.unwrap().people, kept);
        }
    }

    #[test]
    fn an_answer_of_no_use_is_none() {
        let mut cut = says(&GOOD[..60]);
        cut["choices"][0]["finish_reason"] = json!("length");
        let answers = [
            cut,
            says(&GOOD[..60]),
            says(&GOOD.replace("Bauwerk", "Geheimnis")),
            says(&GOOD.replace("satz", "secret")),
            says(r#"{"art": "Detail", "personen": 0, "stichworte": [""], "satz": "secret"}"#),
            json!({"choices": []}),
        ];
        for answer in answers {
            let (_, description) = described(sees(), answer);
            let e = description.unwrap_err();
            assert!(matches!(e, ModelError::Answer(_)), "{e}");
            let told = e.to_string();
            assert!(
                !told.contains("secret") && !told.contains("Geheimnis"),
                "{told}"
            );
        }
    }

    #[test]
    fn nobody_there_is_gone() {
        let nobody = Nobody::new();
        let ollama = Ollama::at(&nobody.address()).unwrap();
        let labeller = Labeller {
            chat: ollama.chat("m"),
            model: "m".into(),
            level: None,
        };
        let e = labeller.describe(b"jpeg").unwrap_err();
        assert!(matches!(e, ModelError::Gone(_)));
    }

    #[test]
    fn who_does_not_see_or_write_cannot_describe() {
        for (can, lack) in [
            (["completion", "tools"], Lack::Seeing),
            (["decision", "vision"], Lack::Writing),
        ] {
            let server = Server::ollama(json!({"capabilities": can}), |_| -> Reply { status(500) });
            let ollama = Ollama::at(&server.address()).unwrap();
            let e = ollama.describer("m").err().unwrap();
            assert!(matches!(e, OllamaError::Cannot { what, .. } if what == lack));
        }
    }
}
