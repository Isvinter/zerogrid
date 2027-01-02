//! Which models help with a book, a calendar or a review: what the user chose, what Ollama
//! has, and what Base takes if nothing is chosen.

use core_book::{Describer, Judge, Writer, Writers};
use ollama_model::{DEFAULT_ADDRESS, Model, Ollama, OllamaError, suggest};
use serde::{Deserialize, Serialize};

pub use self::review::{ReviewModels, of_review, review_writers};

mod review;

/// Low, else a caption sees things that are not on the photo.
const CAPTION_TEMPERATURE: f32 = 0.2;
/// Keeps a text close to its notes, without always saying the same.
const TEXT_TEMPERATURE: f32 = 0.5;

/// What the user chose; `None`: Base decides.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelSettings {
    pub address: Option<String>,
    pub judge: Option<String>,
    pub writer: Option<String>,
}

impl ModelSettings {
    pub fn address(&self) -> &str {
        self.address.as_deref().unwrap_or(DEFAULT_ADDRESS)
    }
}

/// Something for each of the two parts of a model.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ByRole<T> {
    pub judge: T,
    pub writer: T,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModelChoice {
    pub name: String,
    /// In bytes.
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModelState {
    pub address: String,
    pub chosen: ByRole<Option<String>>,
    /// Those Base takes where nothing is chosen.
    pub suggested: ByRole<Option<String>>,
    /// Those a book would be made with: the chosen ones if they are there.
    pub used: ByRole<Option<String>>,
    pub choices: ByRole<Vec<ModelChoice>>,
    /// A code; see [`problem_of`], `model_missing` and `no_model`.
    pub problem: Option<&'static str>,
}

impl ModelState {
    /// Answers within a few seconds, whatever is at the address.
    pub fn now(settings: &ModelSettings) -> ModelState {
        ModelState::ask(Ollama::briefly(settings.address()).as_ref(), settings)
    }

    fn ask(ollama: Result<&Ollama, &OllamaError>, settings: &ModelSettings) -> ModelState {
        let mut state = ModelState {
            address: settings.address().to_owned(),
            chosen: ByRole {
                judge: settings.judge.clone(),
                writer: settings.writer.clone(),
            },
            suggested: ByRole::default(),
            used: ByRole::default(),
            choices: ByRole::default(),
            problem: None,
        };
        let found = ollama.map_err(Clone::clone).and_then(able);
        let (judges, writers) = match found {
            Ok(found) => found,
            Err(error) => {
                state.problem = Some(problem_of(&error));
                return state;
            }
        };
        state.suggested = ByRole {
            judge: suggest(&judges).judge,
            writer: suggest(&writers).writer,
        };
        let used = |chosen: &Option<String>, able: &[Model], suggested: &Option<String>| {
            let there = |name: &&String| able.iter().any(|m| m.name == **name);
            chosen
                .as_ref()
                .filter(there)
                .or(suggested.as_ref())
                .cloned()
        };
        state.used = ByRole {
            judge: used(&state.chosen.judge, &judges, &state.suggested.judge),
            writer: used(&state.chosen.writer, &writers, &state.suggested.writer),
        };
        let lost = |chosen: &Option<String>, used| chosen.is_some() && chosen != used;
        state.problem = if lost(&state.chosen.judge, &state.used.judge)
            || lost(&state.chosen.writer, &state.used.writer)
        {
            Some("model_missing")
        } else if state.used.judge.is_none() || state.used.writer.is_none() {
            Some("no_model")
        } else {
            None
        };
        state.choices = ByRole {
            judge: choices(judges),
            writer: choices(writers),
        };
        state
    }
}

/// The models that can judge, and those that can write.
fn able(ollama: &Ollama) -> Result<(Vec<Model>, Vec<Model>), OllamaError> {
    let models = ollama.models()?;
    let mut judges = Vec::new();
    for model in models.iter().filter(|m| m.sees) {
        // Only this tells of those that always think.
        match ollama.judge(&model.name) {
            Ok(_) => judges.push(model.clone()),
            Err(e @ (OllamaError::Silent | OllamaError::TooOld(_))) => return Err(e),
            // One odd model must not hide the others.
            Err(_) => {}
        }
    }
    let writers = models.into_iter().filter(|m| m.sees && m.writes);
    Ok((judges, writers.collect()))
}

fn choices(models: Vec<Model>) -> Vec<ModelChoice> {
    let choice = |Model { name, size, .. }| ModelChoice { name, size };
    models.into_iter().map(choice).collect()
}

fn problem_of(error: &OllamaError) -> &'static str {
    match error {
        OllamaError::NotHere(_) => "not_here",
        OllamaError::Silent => "ollama_silent",
        OllamaError::TooOld(_) => "ollama_old",
        _ => "ollama_error",
    }
}

/// The models of one run; what nobody does stays plain.
#[derive(Default)]
pub struct Models {
    pub judge: Option<Box<dyn Judge>>,
    captions: Option<Box<dyn Writer>>,
    texts: Option<Box<dyn Writer>>,
    /// What the user should know of the choice.
    pub remarks: Vec<String>,
}

impl Models {
    /// Asks a new [`Ollama`]: one that fell silent is not asked again. Fails
    /// with words for the user if no model can help.
    pub fn open(settings: &ModelSettings) -> Result<Models, String> {
        let ollama = Ollama::at(settings.address()).map_err(|e| german(&e))?;
        let state = ModelState::ask(Ok(&ollama), settings);
        let ByRole { judge, writer } = state.used;
        if judge.is_none() && writer.is_none() {
            return Err(match state.problem {
                Some("no_model" | "model_missing") | None => {
                    "In Ollama ist kein Modell, das bei einem Buch helfen kann.".to_owned()
                }
                Some(problem) => words(problem).to_owned(),
            });
        }
        let mut remarks = Vec::new();
        for (chosen, used) in [(state.chosen.judge, &judge), (state.chosen.writer, &writer)] {
            remarks.extend(used.as_ref().and_then(|used| instead_of(chosen, used)));
        }
        remarks.dedup();
        if judge.is_none() {
            remarks.push(
                "In Ollama ist kein Modell, das Fotos bewerten kann. Ausgewählt sind sie nach \
                 Schärfe und Belichtung."
                    .to_owned(),
            );
        }
        if writer.is_none() {
            remarks.push(
                "In Ollama ist kein Modell, das Fotos sieht und schreiben kann. Die Texte sind \
                 schlicht geblieben."
                    .to_owned(),
            );
        }
        let writes = |of_caption| {
            let writer = writer.as_ref();
            writer
                .map(|name| writer_of(&ollama, name, of_caption))
                .transpose()
                .map_err(|e| german(&e))
        };
        Ok(Models {
            judge: judge
                .map(|name| ollama.judge(&name))
                .transpose()
                .map_err(|e| german(&e))?,
            captions: writes(true)?,
            texts: writes(false)?,
            remarks,
        })
    }

    pub fn writers(&self) -> Writers<'_> {
        Writers {
            captions: self.captions.as_deref(),
            texts: self.texts.as_deref(),
        }
    }
}

/// What to tell if another model helped than the chosen one.
fn instead_of(chosen: Option<String>, used: &str) -> Option<String> {
    let chosen = chosen.filter(|chosen| chosen != used)?;
    Some(format!(
        "Das gewählte Modell „{chosen}“ gibt es in Ollama nicht mehr. Geholfen hat „{used}“."
    ))
}

/// The one that judges the photos of a calendar, which needs no other, and what the
/// user should know of the choice. Fails with words for the user, as [`Models::open`].
pub fn judge(settings: &ModelSettings) -> Result<(Box<dyn Judge>, Option<String>), String> {
    let old = "Ollama ist zu alt für die Kalender.";
    let failed = |e: OllamaError| words_for(problem_of(&e), old);
    let ollama = Ollama::at(settings.address()).map_err(failed)?;
    let state = ModelState::ask(Ok(&ollama), settings);
    let name = judge_of(&state, old)?;
    let judge = ollama.judge(&name).map_err(failed)?;
    Ok((judge, instead_of(state.chosen.judge, &name)))
}

/// The name of the one that judges.
fn judge_of(state: &ModelState, old: &str) -> Result<String, String> {
    let missing = || match state.problem {
        Some("no_model" | "model_missing") | None => {
            "In Ollama ist kein Modell, das Fotos bewerten kann.".to_owned()
        }
        Some(problem) => words_for(problem, old),
    };
    state.used.judge.clone().ok_or_else(missing)
}

/// `old`: what to say if Ollama is too old for this.
fn words_for(problem: &str, old: &str) -> String {
    match problem {
        "ollama_old" => old.to_owned(),
        problem => words(problem).to_owned(),
    }
}

/// The one that writes a single text, with the temperature of a caption or of the
/// others; else a code, as in [`ModelState`].
pub fn writer(settings: &ModelSettings, of_caption: bool) -> Result<Box<dyn Writer>, &'static str> {
    // Somebody waits, so what is there is asked for briefly.
    let state = ModelState::now(settings);
    let Some(name) = state.used.writer else {
        // Which one was chosen does not matter if no other can help either.
        let other = state.problem.filter(|problem| *problem != "model_missing");
        return Err(other.unwrap_or("no_model"));
    };
    Ollama::at(settings.address())
        .and_then(|ollama| writer_of(&ollama, &name, of_caption))
        .map_err(|e| problem_of(&e))
}

/// The one that describes photos: the one that judges them, or the one that
/// writes if that only decides; else a code, as in [`ModelState`].
pub fn describer(settings: &ModelSettings) -> Result<Box<dyn Describer>, &'static str> {
    let state = ModelState::now(settings);
    let writes = |name: &String| state.choices.writer.iter().any(|m| m.name == *name);
    let judge = state.used.judge.filter(writes);
    let Some(name) = judge.or(state.used.writer) else {
        // As for a writer.
        let other = state.problem.filter(|problem| *problem != "model_missing");
        return Err(other.unwrap_or("no_model"));
    };
    Ollama::at(settings.address())
        .and_then(|ollama| ollama.describer(&name))
        .map_err(|e| problem_of(&e))
}

fn writer_of(
    ollama: &Ollama,
    name: &str,
    of_caption: bool,
) -> Result<Box<dyn Writer>, OllamaError> {
    // Only a caption is written about a photo.
    let temperature = match of_caption {
        true => CAPTION_TEMPERATURE,
        false => TEXT_TEMPERATURE,
    };
    ollama.writer(name, of_caption, temperature)
}

fn german(error: &OllamaError) -> String {
    words(problem_of(error)).to_owned()
}

fn words(problem: &str) -> &'static str {
    match problem {
        "not_here" => "Die Adresse von Ollama ist nicht auf diesem Rechner.",
        "ollama_silent" => "Ollama antwortet nicht.",
        "ollama_old" => "Ollama ist zu alt für die Bücher.",
        _ => "Ollama hat keine brauchbare Antwort gegeben.",
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use ollama_model::server::{Reply, Request, Server, says, sees, status};
    use serde_json::{Value, json};

    use super::*;

    pub(crate) fn settings(address: String) -> ModelSettings {
        ModelSettings {
            address: Some(address),
            ..ModelSettings::default()
        }
    }

    /// Ollama with these models, all of which see: a name and what `api/show`
    /// says of it. `answer` answers a chat.
    pub(crate) fn ollama(
        models: Vec<(&'static str, Value)>,
        answer: impl Fn(&Request) -> Reply + Send + 'static,
    ) -> Server {
        Server::try_start(move |request| match request.path.as_str() {
            "/api/tags" => {
                let entries = models.iter().zip(1..).map(|((name, show), size)| {
                    json!({"name": name, "size": size, "capabilities": show["capabilities"]})
                });
                json!({"models": entries.collect::<Vec<_>>()}).into()
            }
            "/api/show" => {
                let name = request.body["model"].as_str().unwrap_or_default();
                let name = name.trim_end_matches(":local");
                let found = models.iter().find(|(known, _)| *known == name);
                found.map_or_else(|| status(404), |(_, show)| show.clone().into())
            }
            _ => answer(request),
        })
        .unwrap()
    }

    /// Answers whatever a book asks for.
    pub(crate) fn helpful(request: &Request) -> Reply {
        if request.body["logprobs"] == true {
            return says("7").into();
        }
        if request.body["response_format"].is_object() {
            return says("{\"art\": \"Landschaft\"}").into();
        }
        says("Rast am Bach").into()
    }

    /// Helps `answers` times, then the model is gone.
    pub(crate) fn helpful_until(answers: usize) -> impl Fn(&Request) -> Reply {
        let asked = AtomicUsize::new(0);
        move |request| match asked.fetch_add(1, Ordering::SeqCst) {
            n if n < answers => helpful(request),
            _ => status(404),
        }
    }

    pub(super) fn thinks() -> Value {
        json!({"capabilities": ["completion", "vision"], "thinking": {"values": ["low"]}})
    }

    fn names(choices: &[ModelChoice]) -> Vec<&str> {
        choices.iter().map(|c| c.name.as_str()).collect()
    }

    #[test]
    fn the_wanted_models_are_used_unless_others_are_chosen() {
        let models = vec![
            ("muse-glimmer-1.5:latest", thinks()),
            ("gemma4:31b", sees()),
            ("other", sees()),
            ("blind", json!({"capabilities": ["completion"]})),
        ];
        let server = ollama(models, helpful);
        let mut settings = settings(server.address());
        let state = ModelState::now(&settings);
        assert_eq!(state.problem, None);
        assert_eq!(state.used.judge.as_deref(), Some("gemma4:31b"));
        assert_eq!(
            state.used.writer.as_deref(),
            Some("muse-glimmer-1.5:latest")
        );
        // One that always thinks cannot judge, one that sees nothing helps with nothing.
        assert_eq!(names(&state.choices.judge), ["gemma4:31b", "other"]);
        assert_eq!(
            names(&state.choices.writer),
            ["muse-glimmer-1.5:latest", "gemma4:31b", "other"]
        );

        settings.judge = Some("other".into());
        settings.writer = Some("removed".into());
        let state = ModelState::now(&settings);
        assert_eq!(state.used.judge.as_deref(), Some("other"));
        assert_eq!(state.chosen.writer.as_deref(), Some("removed"));
        assert_eq!(
            state.used.writer.as_deref(),
            Some("muse-glimmer-1.5:latest")
        );
        assert_eq!(state.problem, Some("model_missing"));
        // What Base would take by itself, whatever is chosen.
        assert_eq!(state.suggested.judge.as_deref(), Some("gemma4:31b"));
        assert_eq!(state.suggested.writer, state.used.writer);
        assert_eq!(Models::open(&settings).unwrap().remarks.len(), 1);
    }

    #[test]
    fn without_a_model_for_a_part_the_other_goes_on() {
        let decides = json!({"capabilities": ["decision", "vision"]});
        let server = ollama(vec![("clef-flash", decides)], helpful);
        let state = ModelState::now(&settings(server.address()));
        assert_eq!(state.problem, Some("no_model"));
        assert_eq!(state.used.judge.as_deref(), Some("clef-flash"));
        assert_eq!(state.used.writer, None);
        let models = Models::open(&settings(server.address())).unwrap();
        assert!(models.judge.is_some() && models.writers().texts.is_none());
        assert_eq!(models.remarks.len(), 1);

        let empty = ollama(Vec::new(), helpful);
        let told = Models::open(&settings(empty.address())).err().unwrap();
        assert!(told.contains("kein Modell"), "{told}");
    }

    #[test]
    fn photos_are_described_by_the_judge_or_else_by_the_writer() {
        let decides = || json!({"capabilities": ["decision", "vision"]});
        let named = |server: &Server, judge: Option<&str>| {
            let mut settings = settings(server.address());
            settings.judge = judge.map(str::to_owned);
            describer(&settings).map(|d| d.model().to_owned())
        };
        let models = vec![
            ("clef-flash", decides()),
            ("gemma4:31b", sees()),
            ("muse-glimmer-1.5", thinks()),
        ];
        let server = ollama(models, helpful);
        assert_eq!(named(&server, None).as_deref(), Ok("gemma4:31b"));
        // It only decides.
        let other = named(&server, Some("clef-flash"));
        assert_eq!(other.as_deref(), Ok("muse-glimmer-1.5"));
        // One that is gone does not matter if another can help.
        assert_eq!(named(&server, Some("gone")).as_deref(), Ok("gemma4:31b"));

        // It cannot judge, but it can describe.
        let server = ollama(vec![("muse-glimmer-1.5", thinks())], helpful);
        assert_eq!(named(&server, None).as_deref(), Ok("muse-glimmer-1.5"));

        let server = ollama(vec![("clef-flash", decides())], helpful);
        assert_eq!(named(&server, None), Err("no_model"));
        assert_eq!(named(&server, Some("gone")), Err("no_model"));
        let address = server.address();
        drop(server);
        let told = describer(&settings(address)).err();
        assert_eq!(told, Some("ollama_silent"));
    }

    #[test]
    fn whatever_is_at_the_address_the_answer_comes_soon() {
        // Takes the connection, but never answers.
        let mute = TcpListener::bind("127.0.0.1:0").unwrap();
        let mute = format!("http://{}", mute.local_addr().unwrap());
        let gone = ollama(Vec::new(), helpful).address();
        for address in [mute, gone] {
            let start = Instant::now();
            let state = ModelState::now(&settings(address.clone()));
            assert_eq!(state.problem, Some("ollama_silent"));
            assert_eq!(state.address, address);
            assert!(start.elapsed() < Duration::from_secs(8));
        }
        let far = ModelState::now(&settings("http://192.168.1.5:11434".into()));
        assert_eq!(far.problem, Some("not_here"));
    }
}
