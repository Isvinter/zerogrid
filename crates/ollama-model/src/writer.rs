use core_book::{ModelError, Writer};
use serde_json::json;

use crate::client::{Chat, Fault};

/// A model that writes texts.
pub(crate) struct Author {
    pub chat: Chat,
    pub sees: bool,
    pub temperature: f32,
    /// The level of thinking of a model that cannot do without.
    pub level: Option<String>,
}

impl Writer for Author {
    fn write(&self, order: &str, jpeg: Option<&[u8]>) -> Result<String, ModelError> {
        self.chat.settle(self.text(order, jpeg))
    }
}

impl Author {
    fn text(&self, order: &str, jpeg: Option<&[u8]>) -> Result<String, Fault> {
        if jpeg.is_some() && !self.sees {
            return Err(Fault::Useless("the model does not see photos"));
        }
        // Thoughts count as tokens too.
        let (effort, room) = match &self.level {
            Some(level) => (level.as_str(), 3000),
            None => ("none", 400),
        };
        let more = json!({
            "temperature": self.temperature,
            "max_tokens": room,
            "reasoning_effort": effort,
        });
        let said = self.chat.complete(order, jpeg, more)?;
        Ok(said.finished()?.to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use serde_json::Value;

    use super::*;
    use crate::server::{Nobody, Reply, Server, always_thinks, says, sees, status};
    use crate::{Lack, Ollama, OllamaError};

    fn writer(server: &Server) -> Box<dyn Writer> {
        let ollama = Ollama::at(&server.address()).unwrap();
        ollama.writer("m", true, 0.5).unwrap()
    }

    /// What is sent for a text, and the text.
    fn written(show: Value, answer: Value) -> (Value, Result<String, ModelError>) {
        let server = Server::ollama(show, move |_| answer.clone().into());
        let text = writer(&server).write("Schreib etwas.", Some(b"jpeg"));
        (server.sent("/v1/chat/completions").remove(0), text)
    }

    #[test]
    fn a_text_is_written_about_a_photo() {
        let mut answer = says(" Rast am Bach\n");
        answer["choices"][0]["message"]["reasoning"] = json!("secret words");
        let (sent, text) = written(sees(), answer);
        assert_eq!(text.unwrap(), "Rast am Bach");
        assert_eq!(sent["model"], "m:local");
        assert_eq!(sent["temperature"], 0.5);
        assert_eq!(sent["reasoning_effort"], "none");
        assert_eq!(sent["max_tokens"], 400);
        let content = &sent["messages"][0]["content"];
        assert_eq!(content[0]["text"], "Schreib etwas.");
        let url = &content[1]["image_url"]["url"];
        assert_eq!(url, "data:image/jpeg;base64,anBlZw==");
    }

    #[test]
    fn without_a_photo_only_the_order_is_sent() {
        let show = json!({"capabilities": ["completion"]});
        let server = Server::ollama(show, |_| says("Rast").into());
        let ollama = Ollama::at(&server.address()).unwrap();
        let e = ollama.writer("m", true, 0.2).err();
        assert!(matches!(e, Some(OllamaError::Cannot { .. })));
        let blind = ollama.writer("m", false, 0.2).unwrap();
        assert_eq!(blind.write("x", None).unwrap(), "Rast");
        let sent = server.sent("/v1/chat/completions");
        assert_eq!(sent[0]["messages"][0]["content"], "x");
        // It would write about a photo it has not seen.
        let e = blind.write("x", Some(b"jpeg"));
        assert!(matches!(e, Err(ModelError::Answer(_))));
        assert_eq!(server.sent("/v1/chat/completions").len(), 1);
    }

    #[test]
    fn a_decision_model_does_not_write() {
        let show = json!({"capabilities": ["decision", "vision"]});
        let server = Server::ollama(show, |_| status(500));
        let ollama = Ollama::at(&server.address()).unwrap();
        let e = ollama.writer("m", false, 0.2).err();
        assert!(matches!(
            e,
            Some(OllamaError::Cannot {
                what: Lack::Writing,
                ..
            })
        ));
    }

    #[test]
    fn a_model_that_always_thinks_gets_its_lowest_level_and_more_room() {
        let (sent, _) = written(always_thinks(), says("Rast"));
        assert_eq!(
            (
                sent["reasoning_effort"].as_str(),
                sent["max_tokens"].as_u64()
            ),
            (Some("low"), Some(3000))
        );
    }

    #[test]
    fn thinking_is_off_wherever_it_can_be() {
        let levels = |values: Value| {
            let show =
                json!({"capabilities": ["completion", "vision"], "thinking": {"values": values}});
            let (sent, _) = written(show, says("Rast"));
            sent["reasoning_effort"].as_str().unwrap().to_string()
        };
        assert_eq!(levels(json!([false, "off", "low", "high"])), "none");
        assert_eq!(levels(json!(["off", "low"])), "none");
        assert_eq!(levels(json!(["none", "minimal"])), "none");
        assert_eq!(levels(json!(["false", "low"])), "none");
        assert_eq!(levels(json!([])), "none");
        assert_eq!(levels(json!(["high", "low", "medium"])), "low");
        assert_eq!(levels(json!(["low", "minimal"])), "minimal");
        assert_eq!(levels(json!(["short", "long"])), "short");
        let (sent, _) = written(json!({"capabilities": ["completion", "vision"]}), says("x"));
        assert_eq!(sent["reasoning_effort"], "none");
    }

    #[test]
    fn an_answer_cut_short_is_no_answer() {
        let mut cut = says("Rast am");
        cut["choices"][0]["finish_reason"] = json!("length");
        for answer in [cut, says(" \n"), json!({"choices": []}), json!([])] {
            let (_, text) = written(sees(), answer);
            let e = text.unwrap_err();
            assert!(matches!(e, ModelError::Answer(_)));
        }
    }

    #[test]
    fn a_huge_answer_is_no_answer() {
        let (_, text) = written(sees(), says(&"a".repeat(5 << 20)));
        assert!(matches!(text, Err(ModelError::Answer(_))));
    }

    /// A writer made without asking what the model can do.
    fn unchecked(ollama: &Ollama) -> Author {
        Author {
            chat: ollama.chat("m"),
            sees: true,
            temperature: 0.2,
            level: None,
        }
    }

    #[test]
    fn nobody_there_is_gone() {
        let nobody = Nobody::new();
        let ollama = Ollama::at(&nobody.address()).unwrap();
        let e = unchecked(&ollama).write("x", None).unwrap_err();
        assert!(matches!(e, ModelError::Gone(_)));
    }

    #[test]
    fn no_answer_in_time_is_gone() {
        let server = Server::start(|_| {
            std::thread::sleep(Duration::from_millis(600));
            says("Rast").into()
        });
        let ollama = Ollama::waiting(&server.address(), Duration::from_millis(200)).unwrap();
        let e = unchecked(&ollama).write("x", None).unwrap_err();
        assert!(matches!(e, ModelError::Gone(_)));
    }

    #[test]
    fn a_model_no_longer_on_this_computer_is_gone() {
        assert_eq!(course(vec![status(404)]), "g");
    }

    /// The writer's answers to these replies: `t`ext, `a`nswer or `g`one.
    fn course(replies: Vec<Reply>) -> String {
        let replies = Mutex::new(replies);
        let server = Server::ollama(sees(), move |_| replies.lock().unwrap().remove(0));
        let writer = writer(&server);
        let mut course = String::new();
        while !course.ends_with('g') && course.len() < 5 {
            course.push(match writer.write("secret order", None) {
                Ok(_) => 't',
                Err(e) => {
                    assert!(!e.to_string().contains("secret"), "{e}");
                    if matches!(e, ModelError::Gone(_)) {
                        'g'
                    } else {
                        'a'
                    }
                }
            });
        }
        course
    }

    #[test]
    fn three_failures_of_the_server_in_a_row_are_the_end() {
        let text = || Reply::from(says("Rast"));
        assert_eq!(course(vec![status(500), status(503), status(500)]), "aag");
        let mixed = vec![status(500), status(500), text(), status(500), status(500)];
        assert_eq!(course(mixed), "aataa");
        let refused = vec![status(500), status(500), status(400), status(500), text()];
        assert_eq!(course(refused), "aaaat");
    }
}
