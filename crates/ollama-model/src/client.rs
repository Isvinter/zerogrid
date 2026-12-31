use std::cell::Cell;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use core_book::{Describer, Judge, ModelError, Prover, Writer};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use ureq::http::{Response, Uri};
use ureq::{Agent, Body};

use crate::describer::Labeller;
use crate::judge::{Decider, Ordinary};
use crate::proof::Reader;
use crate::writer::Author;

/// Where Ollama listens by itself.
pub const DEFAULT_ADDRESS: &str = "http://127.0.0.1:11434";
const DEFAULT_PORT: u16 = 11434;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Enough to tell what models there are, while somebody waits at a window.
const SHORT_TIMEOUT: Duration = Duration::from_secs(4);
/// The first request waits until the model is loaded.
const WHOLE_TIMEOUT: Duration = Duration::from_secs(180);
const MAX_ANSWER: u64 = 4 << 20;
/// So many failures of the server in a row, and the model is gone.
const FAILURES: u32 = 3;

/// Why a model cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OllamaError {
    /// With the address, but without a user.
    #[error("not an http address of this computer: {0}")]
    NotHere(String),
    #[error("Ollama does not answer")]
    Silent,
    /// With its version.
    #[error("Ollama {0} is too old: it does not tell what its models can do and where they run")]
    TooOld(String),
    #[error("Ollama has no model {0}")]
    Unknown(String),
    #[error("the model {0} does not run on this computer")]
    Elsewhere(String),
    #[error("the model {model} cannot {what}")]
    Cannot { model: String, what: Lack },
    #[error("Ollama gave no good answer: {0}")]
    Other(String),
}

/// What a model cannot do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Lack {
    /// It neither writes nor decides about photos.
    #[error("do anything for a book")]
    Anything,
    /// It writes, but not about photos.
    #[error("see photos")]
    Seeing,
    /// It only decides about photos.
    #[error("write texts")]
    Writing,
    /// It writes, also about photos.
    #[error("judge photos, because it always thinks")]
    AlwaysThinks,
}

/// A model on this computer and what it can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub name: String,
    pub sees: bool,
    pub writes: bool,
    /// Made for decisions: it judges, but writes nothing.
    pub decides: bool,
    /// In bytes.
    pub size: u64,
}

/// The Ollama of this computer, for one run: once it left a judge or a writer
/// without an answer, none of those made here waits for it again.
#[derive(Debug, Clone)]
pub struct Ollama {
    line: Line,
    silent: Arc<AtomicBool>,
}

impl Ollama {
    /// Only `http` to `localhost` or a loopback address in its usual form;
    /// without a port it is Ollama's own. Nothing is sent yet.
    pub fn at(address: &str) -> Result<Ollama, OllamaError> {
        Ollama::waiting(address, WHOLE_TIMEOUT)
    }

    /// Like `at`, but only to ask what models there are and what they can: it
    /// waits a few seconds for an answer.
    pub fn briefly(address: &str) -> Result<Ollama, OllamaError> {
        Ollama::waiting(address, SHORT_TIMEOUT)
    }

    /// Like `at`, with the time a whole request may take.
    pub(crate) fn waiting(address: &str, whole: Duration) -> Result<Ollama, OllamaError> {
        let here = loopback(address).ok_or_else(|| not_here(address))?;
        let config = Agent::config_builder()
            // Not even one from the environment.
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_global(Some(whole))
            .max_idle_connections(0)
            .build();
        Ok(Ollama {
            line: Line {
                agent: Agent::new_with_config(config),
                base: format!("http://{here}"),
            },
            silent: Arc::default(),
        })
    }

    /// The models that can write or decide, without those in the cloud.
    pub fn models(&self) -> Result<Vec<Model>, OllamaError> {
        let Tags { models } = self.line.get("/api/tags").map_err(other)?;
        // An odd entry must not hide the others.
        let models: Vec<Tag> = models
            .into_iter()
            .filter_map(|entry| serde_json::from_value(entry).ok())
            .collect();
        if !models.is_empty() && models.iter().all(|m| m.about.capabilities.is_none()) {
            return Err(self.too_old());
        }
        Ok(models
            .into_iter()
            .filter(|m| !in_cloud(&m.name) && !m.about.elsewhere())
            .map(|m| Model {
                sees: m.about.can("vision"),
                writes: m.about.can("completion"),
                decides: m.about.can("decision"),
                name: m.name,
                size: m.size,
            })
            .filter(|m| m.writes || m.decides)
            .collect())
    }

    pub fn judge(&self, model: &str) -> Result<Box<dyn Judge>, OllamaError> {
        let model = plain(model)?;
        let about = self.about(model)?;
        if !about.can("vision") {
            return Err(cannot(model, Lack::Seeing));
        }
        if about.can("decision") {
            return Ok(Box::new(Decider(self.chat(model))));
        }
        if about.level().is_some() {
            return Err(cannot(model, Lack::AlwaysThinks));
        }
        Ok(Box::new(Ordinary(self.chat(model))))
    }

    /// `sees`: whether it will be given photos.
    pub fn writer(
        &self,
        model: &str,
        sees: bool,
        temperature: f32,
    ) -> Result<Box<dyn Writer>, OllamaError> {
        let model = plain(model)?;
        let about = self.about(model)?;
        if !about.can("completion") {
            return Err(cannot(model, Lack::Writing));
        }
        if sees && !about.can("vision") {
            return Err(cannot(model, Lack::Seeing));
        }
        Ok(Box::new(Author {
            chat: self.chat(model),
            sees,
            temperature,
            level: about.level(),
        }))
    }

    /// For one that sees and writes, also if it always thinks.
    pub fn describer(&self, model: &str) -> Result<Box<dyn Describer>, OllamaError> {
        let model = plain(model)?;
        let about = self.about(model)?;
        if !about.can("completion") {
            return Err(cannot(model, Lack::Writing));
        }
        if !about.can("vision") {
            return Err(cannot(model, Lack::Seeing));
        }
        Ok(Box::new(Labeller {
            chat: self.chat(model),
            model: model.to_string(),
            level: about.level(),
        }))
    }

    /// For one that writes, also if it always thinks. It is sent no photos.
    pub fn prover(&self, model: &str) -> Result<Box<dyn Prover>, OllamaError> {
        let model = plain(model)?;
        let about = self.about(model)?;
        if !about.can("completion") {
            return Err(cannot(model, Lack::Writing));
        }
        Ok(Box::new(Reader {
            chat: self.chat(model),
            level: about.level(),
        }))
    }

    /// `model` as `plain` gives it.
    pub(crate) fn chat(&self, model: &str) -> Chat {
        Chat {
            line: self.line.clone(),
            silent: self.silent.clone(),
            model: local(model),
            failures: Cell::new(0),
        }
    }

    /// What Ollama says of a model on this computer that can help.
    fn about(&self, model: &str) -> Result<About, OllamaError> {
        let show = |name: &str| -> Result<About, Fault> {
            self.line.post("/api/show", &json!({"model": name}))
        };
        let about = show(model).map_err(|fault| match fault {
            Fault::Status(400 | 404) => OllamaError::Unknown(model.to_string()),
            fault => other(fault),
        })?;
        let here = |about: &About| match about.elsewhere() {
            true => Err(OllamaError::Elsewhere(model.to_string())),
            false => Ok(()),
        };
        here(&about)?;
        if about.capabilities.is_none() {
            return Err(self.too_old());
        }
        // Photos and notes are only sent to this name.
        let sent_to = show(&local(model)).map_err(|fault| match fault {
            Fault::Status(400 | 404) => self.too_old(),
            fault => other(fault),
        })?;
        here(&sent_to)?;
        if !about.can("completion") && !(about.can("decision") && about.can("vision")) {
            return Err(cannot(model, Lack::Anything));
        }
        Ok(about)
    }

    fn too_old(&self) -> OllamaError {
        match self.line.get("/api/version") {
            Ok(Version { version }) => OllamaError::TooOld(version),
            Err(fault) => other(fault),
        }
    }
}

/// The address if it surely is one of this computer. `localhost` becomes a
/// number, so no name is ever looked up.
fn loopback(address: &str) -> Option<SocketAddr> {
    let uri: Uri = address.parse().ok()?;
    let authority = uri.authority()?;
    let host = authority.host();
    let port = authority.port();
    // Whatever is neither host nor port, such as a user, is refused.
    let plain = match &port {
        Some(port) => authority.as_str() == format!("{host}:{port}"),
        None => authority.as_str() == host,
    };
    let bare = matches!(uri.path(), "" | "/") && uri.query().is_none();
    if uri.scheme_str() != Some("http") || !plain || !bare {
        return None;
    }
    let ip = if host.eq_ignore_ascii_case("localhost") {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else {
        let v6 = host.strip_prefix('[').and_then(|h| h.strip_suffix(']'));
        v6.unwrap_or(host).parse().ok()?
    };
    let port = port.map_or(DEFAULT_PORT, |port| port.as_u16());
    ip.is_loopback().then_some(SocketAddr::new(ip, port))
}

fn not_here(address: &str) -> OllamaError {
    OllamaError::NotHere(match address.rsplit_once('@') {
        Some((_, host)) => format!("…@{host}"),
        None => address.to_string(),
    })
}

/// The name without `:local`, unless it names a cloud model. Ollama drops
/// blanks when it reads a name, so one with blanks could hide a cloud model.
fn plain(model: &str) -> Result<&str, OllamaError> {
    let mut name = model;
    while let Some((rest, end)) = name.rsplit_once(':')
        && end.eq_ignore_ascii_case("local")
    {
        name = rest;
    }
    if name.is_empty() || name.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return Err(OllamaError::Unknown(model.to_string()));
    }
    if in_cloud(name) {
        return Err(OllamaError::Elsewhere(model.to_string()));
    }
    Ok(name)
}

/// The name that never means a model in the cloud.
fn local(model: &str) -> String {
    format!("{model}:local")
}

fn in_cloud(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(":cloud") || name.ends_with("-cloud")
}

fn cannot(model: &str, what: Lack) -> OllamaError {
    OllamaError::Cannot {
        model: model.to_string(),
        what,
    }
}

fn other(fault: Fault) -> OllamaError {
    match fault {
        Fault::Silent => OllamaError::Silent,
        Fault::Status(status) => OllamaError::Other(format!("status {status}")),
        Fault::Useless(why) => OllamaError::Other(why.to_string()),
    }
}

#[derive(Deserialize)]
struct Version {
    version: String,
}

#[derive(Deserialize)]
struct Tags {
    models: Vec<Value>,
}

#[derive(Deserialize)]
struct Tag {
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(flatten)]
    about: About,
}

#[derive(Deserialize)]
struct About {
    capabilities: Option<Vec<String>>,
    remote_host: Option<String>,
    remote_model: Option<String>,
    #[serde(default)]
    thinking: Value,
}

impl About {
    fn can(&self, what: &str) -> bool {
        self.capabilities.iter().flatten().any(|c| c == what)
    }

    /// Whether Ollama passes requests to this model on to the net.
    fn elsewhere(&self) -> bool {
        let remote = [&self.remote_host, &self.remote_model];
        remote.into_iter().flatten().any(|r| !r.is_empty())
    }

    /// The lowest level of thinking, if it cannot be switched off.
    fn level(&self) -> Option<String> {
        let values = self.thinking["values"].as_array()?;
        let off = |v: &Value| *v == false || ["false", "off", "none"].iter().any(|o| v == o);
        if values.is_empty() || values.iter().any(off) {
            return None;
        }
        let known = ["minimal", "low", "medium", "high", "xhigh", "max"];
        let lowest = known
            .into_iter()
            .find(|level| values.iter().any(|v| v == level));
        let first = || values.iter().find_map(Value::as_str);
        Some(lowest.or_else(first).unwrap_or("low").to_string())
    }
}

/// Why a request gave nothing. Never with words of the answer, which may
/// repeat a note.
pub(crate) enum Fault {
    Silent,
    Status(u16),
    Useless(&'static str),
}

/// The way to Ollama.
#[derive(Debug, Clone)]
struct Line {
    agent: Agent,
    /// `http://ip:port`
    base: String,
}

impl Line {
    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Fault> {
        read(self.agent.get(format!("{}{path}", self.base)).call())
    }

    fn post<T: DeserializeOwned>(&self, path: &str, body: &Value) -> Result<T, Fault> {
        let request = self.agent.post(format!("{}{path}", self.base));
        let request = request.header("Content-Type", "application/json");
        read(request.send(body.to_string()))
    }
}

fn read<T: DeserializeOwned>(answer: Result<Response<Body>, ureq::Error>) -> Result<T, Fault> {
    let mut answer = answer.map_err(fault)?;
    if !answer.status().is_success() {
        return Err(Fault::Status(answer.status().as_u16()));
    }
    let body = answer.body_mut().with_config().limit(MAX_ANSWER);
    let bytes = body.read_to_vec().map_err(fault)?;
    serde_json::from_slice(&bytes).map_err(|_| Fault::Useless("it has an unknown form"))
}

fn fault(error: ureq::Error) -> Fault {
    use ureq::Error::{BodyExceedsLimit, Http, LargeResponseHeader, Protocol};
    match error {
        BodyExceedsLimit(_) | LargeResponseHeader(..) => Fault::Useless("it is too long"),
        Http(_) | Protocol(_) => Fault::Useless("it is no proper HTTP"),
        _ => Fault::Silent,
    }
}

/// Requests to one model.
pub(crate) struct Chat {
    line: Line,
    /// Whether Ollama did not answer one of the same run.
    silent: Arc<AtomicBool>,
    /// Ends in `:local`: should the name have come to mean a model in the cloud
    /// since it was checked, Ollama refuses instead of passing photos on.
    pub model: String,
    /// Failures of the server in a row.
    failures: Cell<u32>,
}

impl Chat {
    pub fn post<T: DeserializeOwned>(&self, path: &str, body: &Value) -> Result<T, Fault> {
        if self.silent.load(Ordering::Relaxed) {
            return Err(Fault::Silent);
        }
        let answer = self.line.post(path, body);
        if matches!(answer, Err(Fault::Silent)) {
            self.silent.store(true, Ordering::Relaxed);
        }
        answer
    }

    /// The answer to `order`, perhaps about a photo. `more` is added to the request.
    pub fn complete(&self, order: &str, jpeg: Option<&[u8]>, more: Value) -> Result<Said, Fault> {
        let content = match jpeg {
            None => json!(order),
            Some(jpeg) => json!([
                {"type": "text", "text": order},
                {"type": "image_url", "image_url": {
                    "url": format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)),
                }},
            ]),
        };
        let mut body = json!({
            "model": self.model,
            "messages": [{"role": "user", "content": content}],
        });
        if let (Value::Object(body), Value::Object(more)) = (&mut body, more) {
            body.extend(more);
        }
        let Completion { choices } = self.post("/v1/chat/completions", &body)?;
        let first = choices.into_iter().next();
        first.ok_or(Fault::Useless("it is empty"))
    }

    /// What the caller learns after each judgement or text.
    pub fn settle<T>(&self, result: Result<T, Fault>) -> Result<T, ModelError> {
        let failures = match &result {
            Err(Fault::Status(500..)) => self.failures.get() + 1,
            _ => 0,
        };
        self.failures.set(failures);
        result.map_err(|fault| match fault {
            Fault::Silent => ModelError::Gone("Ollama does not answer".into()),
            Fault::Status(404) => {
                ModelError::Gone("the model is no longer on this computer".into())
            }
            Fault::Status(status) if failures >= FAILURES => {
                ModelError::Gone(format!("status {status}, {failures} times in a row"))
            }
            Fault::Status(status) => ModelError::Answer(format!("status {status}")),
            Fault::Useless(why) => ModelError::Answer(why.into()),
        })
    }
}

#[derive(Deserialize)]
struct Completion {
    choices: Vec<Said>,
}

#[derive(Deserialize)]
pub(crate) struct Said {
    message: Message,
    finish_reason: Option<String>,
    logprobs: Option<Logprobs>,
}

#[derive(Deserialize)]
struct Message {
    content: Option<String>,
}

#[derive(Deserialize)]
struct Logprobs {
    content: Option<Vec<Token>>,
}

#[derive(Deserialize)]
pub(crate) struct Token {
    pub token: Option<String>,
    pub top_logprobs: Option<Vec<Top>>,
}

#[derive(Deserialize)]
pub(crate) struct Top {
    pub token: Option<String>,
    pub logprob: Option<f64>,
}

impl Said {
    /// The text, finished or not.
    pub fn text(&self) -> &str {
        self.message.content.as_deref().unwrap_or_default().trim()
    }

    pub fn finished(&self) -> Result<&str, Fault> {
        if self.finish_reason.as_deref() != Some("stop") {
            return Err(Fault::Useless("it was cut short"));
        }
        match self.text() {
            "" => Err(Fault::Useless("it is empty")),
            text => Ok(text),
        }
    }

    pub fn tokens(&self) -> impl Iterator<Item = &Token> {
        self.logprobs.iter().flat_map(|l| &l.content).flatten()
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::sync::atomic::AtomicUsize;

    use core_book::ModelError;
    use serde_json::json;

    use super::*;
    use crate::server::{Nobody, Reply, Server, says, sees, status};

    #[test]
    fn an_address_elsewhere_is_refused() {
        for a in [
            "http://192.168.1.5:11434",
            "http://127.0.0.1.example.com",
            "http://localhost@example.com",
            "https://ollama.com",
            "https://127.0.0.1:11434",
            "http://me:secret@127.0.0.1:11434",
            "http://127.0.0.1:11434@example.com",
            "http://localhost.example.com:11434",
            "http://0.0.0.0:11434",
            "http://[::]:11434",
            "http://[::ffff:192.168.1.5]:11434",
            "http://127.1:11434",
            "http://2130706433:11434",
            "http://0x7f.0.0.1:11434",
            "http://0177.0.0.1:11434",
            "http://127.0.0.01:11434",
            "http://127.0.0.1.:11434",
            "http://localhost.:11434",
            "http://[::1%lo]:11434",
            "http://[::1%25lo]:11434",
            "http://127.0.0.1:99999",
            "http://127.0.0.1:",
            "http://127.0.0.1:11434/elsewhere",
            "http://127.0.0.1:11434/?to=example.com",
            "http://127.0.0.1\\@example.com",
            "127.0.0.1:11434",
            "localhost",
            "",
        ] {
            assert!(matches!(Ollama::at(a), Err(OllamaError::NotHere(_))), "{a}");
        }
    }

    #[test]
    fn an_address_here_is_kept_as_numbers() {
        // A name is never looked up, so it cannot lead elsewhere.
        for (given, asked) in [
            (DEFAULT_ADDRESS, "http://127.0.0.1:11434"),
            ("http://localhost:4000", "http://127.0.0.1:4000"),
            ("http://LocalHost/", "http://127.0.0.1:11434"),
            ("http://127.8.9.10:4000/", "http://127.8.9.10:4000"),
            ("http://[::1]:4000", "http://[::1]:4000"),
        ] {
            assert_eq!(Ollama::at(given).unwrap().line.base, asked);
        }
    }

    #[test]
    fn a_refused_address_does_not_tell_its_user() {
        for address in [
            "http://me:secret@127.0.0.1:11434",
            "http://me:secret@pass@example.com",
            "me:secret://x@example.com",
            "http://me:secret@not an address",
        ] {
            let e = Ollama::at(address).unwrap_err();
            let told = format!("{e} {e:?}");
            assert!(!told.contains("secret") && !told.contains("me:"), "{told}");
        }
        let e = Ollama::at("http://192.168.1.5:11434").unwrap_err();
        assert!(e.to_string().contains("http://192.168.1.5:11434"));
    }

    #[test]
    fn a_connection_has_5_s_and_a_whole_request_180_s() {
        let ollama = Ollama::at(DEFAULT_ADDRESS).unwrap();
        let limits = ollama.line.agent.config().timeouts();
        assert_eq!(limits.connect, Some(Duration::from_secs(5)));
        assert_eq!(limits.global, Some(Duration::from_secs(180)));
        // Whoever waits at a window is not kept for minutes.
        let brief = Ollama::briefly(DEFAULT_ADDRESS).unwrap();
        let limits = brief.line.agent.config().timeouts();
        assert_eq!(limits.global, Some(Duration::from_secs(4)));
    }

    #[test]
    fn a_name_that_ollama_would_read_otherwise_is_never_sent() {
        let server = Server::start(|_| sees().into());
        let ollama = Ollama::at(&server.address()).unwrap();
        for name in [
            "big:cloud ",
            " big:cloud",
            "big: cloud",
            "big:120b-cloud\n",
            "big:cloud\u{a0}",
            "big:cloud\u{0}",
            "big:cloud :local",
            "here:4b ",
            "",
            ":local",
        ] {
            let judge = ollama.judge(name).err();
            assert!(matches!(judge, Some(OllamaError::Unknown(_))), "{name:?}");
            let writer = ollama.writer(name, false, 0.2).err();
            assert!(matches!(writer, Some(OllamaError::Unknown(_))), "{name:?}");
        }
        for name in ["big:CLOUD", "big:120b-Cloud", "big:cloud:local"] {
            let judge = ollama.judge(name).err();
            assert!(matches!(judge, Some(OllamaError::Elsewhere(_))), "{name}");
        }
        assert_eq!(server.requests(), 0);
    }

    #[test]
    fn local_is_said_once() {
        let server = Server::ollama(sees(), |_| says("Hallo").into());
        let ollama = Ollama::at(&server.address()).unwrap();
        for name in ["m", "m:4b", "m:4b:local", "m:4b:Local", "m:local:local"] {
            let writer = ollama.writer(name, false, 0.2).unwrap();
            writer.write("x", None).unwrap();
        }
        let names = |path| -> Vec<Value> {
            let sent = server.sent(path);
            sent.iter().map(|body| body["model"].clone()).collect()
        };
        // The plain name first: only it tells of a cloud model.
        let shown = |name: &str| [json!(name), json!(format!("{name}:local"))];
        assert_eq!(
            names("/api/show"),
            ["m", "m:4b", "m:4b", "m:4b", "m"].map(shown).concat()
        );
        assert_eq!(
            names("/v1/chat/completions"),
            [
                "m:local",
                "m:4b:local",
                "m:4b:local",
                "m:4b:local",
                "m:local"
            ]
        );
    }

    #[test]
    fn an_odd_entry_does_not_hide_the_other_models() {
        let tags = json!({"models": [
            {"name": "odd", "size": null, "capabilities": ["completion"]},
            {"size": 7, "capabilities": ["completion"]},
            "odd",
            entry("here:4b", &["completion"]),
        ]});
        let server = Server::start(move |_| tags.clone().into());
        let models = Ollama::at(&server.address()).unwrap().models().unwrap();
        let names: Vec<&str> = models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["here:4b"]);
    }

    const CHILD: &str = "OLLAMA_MODEL_TEST_ADDRESS";

    #[test]
    fn a_proxy_of_the_environment_is_not_used() {
        if let Ok(address) = std::env::var(CHILD) {
            let writer = Ollama::at(&address).unwrap().writer("m", true, 0.2);
            assert_eq!(writer.unwrap().write("x", Some(b"jpeg")).unwrap(), "Hallo");
            return;
        }
        let server = Server::ollama(sees(), |_| says("Hallo").into());
        let proxy = Server::start(|_| status(502));
        let mut child = Command::new(std::env::current_exe().unwrap());
        child
            .args([
                "--exact",
                "client::tests::a_proxy_of_the_environment_is_not_used",
            ])
            .env(CHILD, server.address())
            .env_remove("NO_PROXY")
            .env_remove("no_proxy");
        for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
            child.env(name, proxy.address());
            child.env(name.to_lowercase(), proxy.address());
        }
        let done = child.output().unwrap();
        assert_eq!(proxy.requests(), 0);
        assert!(done.status.success());
        assert_eq!(server.requests(), 3);
    }

    #[test]
    fn a_redirect_is_not_followed() {
        for code in [301, 302, 303, 307, 308] {
            let elsewhere = Server::start(|_| says("Hallo").into());
            let to = elsewhere.address();
            let server = Server::ollama(sees(), move |_| Reply {
                location: Some(format!("{to}/v1/chat/completions")),
                ..status(code)
            });
            let ollama = Ollama::at(&server.address()).unwrap();
            let e = ollama.writer("m", false, 0.2).unwrap().write("x", None);
            assert!(matches!(e, Err(ModelError::Answer(_))), "{code}");
            assert_eq!(elsewhere.requests(), 0);
        }
    }

    fn entry(name: &str, capabilities: &[&str]) -> Value {
        json!({"name": name, "size": 7, "capabilities": capabilities})
    }

    #[test]
    fn a_cloud_model_is_refused_and_not_listed() {
        let mut host = entry("host", &["completion"]);
        host["remote_host"] = json!("https://ollama.com:443");
        let mut model = entry("model", &["completion"]);
        model["remote_model"] = json!("big");
        let tags = json!({"models": [
            entry("here:4b", &["completion", "vision"]),
            entry("big:cloud", &["completion"]),
            entry("big:120b-cloud", &["completion"]),
            host,
            model,
        ]});
        let server = Server::start(move |request| match request.path.as_str() {
            "/api/tags" => tags.clone().into(),
            _ => {
                let mut show = sees();
                match request.body["model"].as_str() {
                    Some("host") => show["remote_host"] = json!("https://ollama.com:443"),
                    Some("model") => show["remote_model"] = json!("big"),
                    _ => {}
                }
                show.into()
            }
        });
        let ollama = Ollama::at(&server.address()).unwrap();
        let names: Vec<String> = ollama
            .models()
            .unwrap()
            .into_iter()
            .map(|m| m.name)
            .collect();
        assert_eq!(names, ["here:4b"]);
        assert!(ollama.judge("here:4b").is_ok());
        for name in ["big:cloud", "big:120b-cloud", "Big:Cloud", "host", "model"] {
            let judge = ollama.judge(name).err();
            assert!(matches!(judge, Some(OllamaError::Elsewhere(_))), "{name}");
            let writer = ollama.writer(name, false, 0.2).err();
            assert!(matches!(writer, Some(OllamaError::Elsewhere(_))), "{name}");
        }
    }

    #[test]
    fn models_say_what_they_can() {
        let tags = json!({"models": [
            entry("both", &["completion", "vision", "tools"]),
            entry("text", &["completion"]),
            entry("clef-flash", &["decision", "vision"]),
            entry("bge-m3", &["embedding"]),
            {"name": "nothing", "size": 7},
        ]});
        let server = Server::start(move |_| tags.clone().into());
        let models = Ollama::at(&server.address()).unwrap().models().unwrap();
        let model = |name: &str, sees, writes, decides| Model {
            name: name.into(),
            sees,
            writes,
            decides,
            size: 7,
        };
        assert_eq!(
            models,
            [
                model("both", true, true, false),
                model("text", false, true, false),
                model("clef-flash", true, false, true),
            ]
        );
    }

    #[test]
    fn an_ollama_that_does_not_tell_what_models_can_is_too_old() {
        let server = Server::start(|request| match request.path.as_str() {
            "/api/version" => json!({"version": "0.5.1"}).into(),
            "/api/tags" => json!({"models": [{"name": "m", "size": 7}]}).into(),
            _ => json!({"details": {}}).into(),
        });
        let ollama = Ollama::at(&server.address()).unwrap();
        for e in [ollama.models().err(), ollama.judge("m").err()] {
            assert!(matches!(e, Some(OllamaError::TooOld(v)) if v == "0.5.1"));
        }
    }

    #[test]
    fn an_ollama_that_does_not_know_local_is_too_old() {
        for refusal in [400, 404] {
            let server = Server::start(move |request| match request.path.as_str() {
                "/api/version" => json!({"version": "0.11.0"}).into(),
                _ if request.body["model"] == "m:local" => status(refusal),
                _ if request.body["model"] == "far" => {
                    let mut show = sees();
                    show["remote_model"] = json!("big");
                    show.into()
                }
                _ => sees().into(),
            });
            let ollama = Ollama::at(&server.address()).unwrap();
            let writer = ollama.writer("m", false, 0.2).err();
            for e in [ollama.judge("m").err(), writer] {
                assert!(matches!(e, Some(OllamaError::TooOld(v)) if v == "0.11.0"));
            }
            let e = ollama.judge("far").err();
            assert!(matches!(e, Some(OllamaError::Elsewhere(_))));
        }
        // Another failure says nothing of its age.
        let server = Server::start(|request| match request.body["model"].as_str() {
            Some("m") => sees().into(),
            _ => status(500),
        });
        let e = Ollama::at(&server.address()).unwrap().judge("m").err();
        assert!(matches!(e, Some(OllamaError::Other(_))));
    }

    #[test]
    fn a_model_whose_local_name_leads_elsewhere_is_refused() {
        let server = Server::start(|request| {
            let mut show = sees();
            if request.body["model"] == "m:local" {
                show["remote_host"] = json!("https://example.com");
            }
            show.into()
        });
        let ollama = Ollama::at(&server.address()).unwrap();
        for e in [ollama.judge("m").err(), ollama.writer("m", true, 0.2).err()] {
            assert_eq!(e, Some(OllamaError::Elsewhere("m".into())));
        }
    }

    #[test]
    fn a_silent_ollama_is_waited_for_once() {
        let slow = Duration::from_millis(600);
        let asked = AtomicUsize::new(0);
        let server = Server::ollama(sees(), move |_| {
            if asked.fetch_add(1, Ordering::SeqCst) == 0 {
                std::thread::sleep(slow);
            }
            says("Hallo").into()
        });
        let run = || Ollama::waiting(&server.address(), Duration::from_millis(200)).unwrap();
        let ollama = run();
        let judge = ollama.judge("m").unwrap();
        let writer = ollama.writer("other", true, 0.2).unwrap();
        assert!(matches!(judge.judge(b"x"), Err(ModelError::Gone(_))));
        assert!(matches!(writer.write("x", None), Err(ModelError::Gone(_))));
        // By then the server has noted whoever asked.
        std::thread::sleep(2 * slow);
        assert_eq!(server.sent("/v1/chat/completions").len(), 1);
        // A new run asks again.
        let writer = run().writer("m", true, 0.2).unwrap();
        assert_eq!(writer.write("x", None).unwrap(), "Hallo");
    }

    #[test]
    fn a_model_that_is_gone_does_not_stop_the_others() {
        let server = Server::ollama(sees(), |request| match request.body["model"].as_str() {
            Some("m:local") => status(404),
            _ => says("Hallo").into(),
        });
        let ollama = Ollama::at(&server.address()).unwrap();
        let judge = ollama.judge("m").unwrap();
        let writer = ollama.writer("other", true, 0.2).unwrap();
        assert!(matches!(judge.judge(b"x"), Err(ModelError::Gone(_))));
        assert_eq!(writer.write("x", None).unwrap(), "Hallo");
    }

    #[test]
    fn a_missing_model_is_unknown() {
        let server = Server::start(|_| status(404));
        let ollama = Ollama::at(&server.address()).unwrap();
        let e = ollama.judge("m").err();
        assert!(matches!(e, Some(OllamaError::Unknown(m)) if m == "m"));
    }

    #[test]
    fn a_failure_of_the_server_is_told_by_its_status_only() {
        let server = Server::start(|_| status(500));
        let e = Ollama::at(&server.address()).unwrap().models().unwrap_err();
        assert_eq!(e, OllamaError::Other("status 500".into()));
    }

    #[test]
    fn without_an_ollama_it_is_silent() {
        let nobody = Nobody::new();
        let ollama = Ollama::at(&nobody.address()).unwrap();
        assert!(matches!(ollama.models(), Err(OllamaError::Silent)));
        assert!(matches!(ollama.judge("m"), Err(OllamaError::Silent)));
    }
}
