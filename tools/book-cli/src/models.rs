//! Which model does what for a book, checked before any work.

use core_book::{Judge, Prover, Writer, Writers};
use ollama_model::{DEFAULT_ADDRESS, Lack, Ollama, OllamaError};

use crate::cli::{ModelArgs, ReviewModelArgs};
use crate::german::{self, MODELS};

/// Keeps a text close to its notes, without always saying the same.
const TEMPERATURE: f32 = 0.5;
/// Lower, else a caption sees things that are not on the photo.
const CAPTION_TEMPERATURE: f32 = 0.2;

/// What nobody does stays as it is without a model.
#[derive(Default)]
pub struct Models {
    pub judge: Option<Box<dyn Judge>>,
    captions: Option<Box<dyn Writer>>,
    texts: Option<Box<dyn Writer>>,
}

impl Models {
    /// Asks Ollama whether each model is there and can do its part.
    pub fn check(args: &ModelArgs) -> Result<Models, String> {
        // Each with whether it was named for this part alone.
        let of = |own: &Option<String>| {
            let own = own.clone().map(|name| (name, true));
            own.or_else(|| args.model.clone().map(|name| (name, false)))
        };
        let judge = of(&args.judge_model);
        let captions = of(&args.caption_model);
        let texts = of(&args.text_model);
        let writes = captions.is_some() || texts.is_some();
        if args.temperature.is_some() && !writes {
            return Err(
                "--temperature gilt nur fürs Schreiben, und dafür fehlt ein Modell: --model, \
                 --caption-model oder --text-model."
                    .to_owned(),
            );
        }
        if judge.is_none() && !writes {
            return match args.ollama {
                Some(_) => Err(
                    "--ollama allein bewirkt nichts. Es fehlt ein Modell, zum Beispiel: \
                     --model gemma4:31b"
                        .to_owned(),
                ),
                None => Ok(Models::default()),
            };
        }

        let ollama = connect(args.ollama.as_deref())?;
        let judge = judge.map(|(name, own)| {
            let judge = ollama.judge(&name);
            judge.map_err(|e| refused(e, own.then_some("--judge-model")))
        });
        let judge = judge.transpose()?;
        let captions = captions.map(|(name, own)| {
            let writer =
                ollama.writer(&name, true, args.temperature.unwrap_or(CAPTION_TEMPERATURE));
            writer.map_err(|e| refused(e, own.then_some("--caption-model")))
        });
        let captions = captions.transpose()?;
        let texts = texts.map(|(name, own)| {
            let writer = ollama.writer(&name, false, args.temperature.unwrap_or(TEMPERATURE));
            writer.map_err(|e| refused(e, own.then_some("--text-model")))
        });
        Ok(Models {
            judge,
            captions,
            texts: texts.transpose()?,
        })
    }

    pub fn any(&self) -> bool {
        self.judge.is_some() || self.captions.is_some() || self.texts.is_some()
    }

    pub fn writers(&self) -> Writers<'_> {
        Writers {
            captions: self.captions.as_deref(),
            texts: self.texts.as_deref(),
        }
    }
}

/// The model that judges the photos of a calendar.
pub fn calendar_judge(name: &str, address: Option<&str>) -> Result<Box<dyn Judge>, String> {
    let judge = connect(address).and_then(|ollama| {
        let judge = ollama.judge(name);
        judge.map_err(|e| refused(e, Some("--model")))
    });
    judge.map_err(|why| format!("{why} Ohne ein Modell geht es mit --plain."))
}

/// Who writes the chapters of a review and who reads them against the facts.
pub type Texts = (Box<dyn Writer>, Box<dyn Prover>);

/// The models of a review.
pub struct ReviewModels {
    pub judge: Box<dyn Judge>,
    /// `None` if the model of the photos, which is to read the texts, can only decide.
    pub texts: Option<Texts>,
}

/// The model of the photos also reads what that of the texts writes.
pub fn of_review(args: &ReviewModelArgs) -> Result<ReviewModels, String> {
    let models = connect(args.ollama.as_deref()).and_then(|ollama| {
        let judge = ollama.judge(&args.foto_modell);
        Ok(ReviewModels {
            judge: judge.map_err(|e| refused(e, Some("--foto-modell")))?,
            texts: texts_of(&ollama, args)?,
        })
    });
    models.map_err(|why| format!("{why} Ohne ein Modell geht es mit --ohne-modell."))
}

/// The models for a text alone.
pub fn of_review_text(args: &ReviewModelArgs) -> Result<Texts, String> {
    let texts = texts_of(&connect(args.ollama.as_deref())?, args)?;
    texts.ok_or_else(|| {
        format!(
            "Das Modell „{}“ kann nur bewerten und keinen Text prüfen. Nimm für --foto-modell ein \
             anderes. Welche passen, zeigt: {MODELS}",
            args.foto_modell
        )
    })
}

fn texts_of(ollama: &Ollama, args: &ReviewModelArgs) -> Result<Option<Texts>, String> {
    let prover = match ollama.prover(&args.foto_modell) {
        Err(OllamaError::Cannot { .. }) => return Ok(None),
        prover => prover.map_err(|e| refused(e, Some("--foto-modell")))?,
    };
    let writer = ollama.writer(&args.text_modell, false, TEMPERATURE);
    let writer = writer.map_err(|e| refused(e, Some("--text-modell")))?;
    Ok(Some((writer, prover)))
}

fn connect(address: Option<&str>) -> Result<Ollama, String> {
    Ollama::at(address.unwrap_or(DEFAULT_ADDRESS)).map_err(german::ollama)
}

/// Why a model cannot be used and what to do instead. `own` is the option that
/// named it, unless it was `--model`.
fn refused(error: OllamaError, own: Option<&str>) -> String {
    let OllamaError::Cannot { model, what } = &error else {
        return german::ollama(error);
    };
    let advice = match (own, what) {
        (_, Lack::Anything) => format!("Nimm ein anderes. Welche passen, zeigt: {MODELS}"),
        (Some(option), Lack::Seeing | Lack::Writing | Lack::AlwaysThinks) => {
            format!("Nimm für {option} ein anderes. Welche passen, zeigt: {MODELS}")
        }
        (None, Lack::Writing) => format!(
            "Ein Modell, das nur entscheidet, ist zum Bewerten da. Zum Schreiben braucht es ein \
             zweites, zum Beispiel: --judge-model {model} --model gemma4:31b"
        ),
        (None, Lack::Seeing) => format!(
            "Es kann nur Tagestexte, Zitate und den Titel schreiben. Für das Übrige braucht es \
             ein zweites, zum Beispiel: --text-model {model} --model gemma4:31b"
        ),
        (None, Lack::AlwaysThinks) => "Nimm zum Bewerten ein anderes dazu, zum Beispiel: \
                      --judge-model gemma4:31b"
            .to_owned(),
    };
    format!("{} {advice}", german::ollama(error))
}

/// A line for each model that can do something for a book.
pub fn list(address: Option<&str>) -> Result<Vec<String>, String> {
    let ollama = connect(address)?;
    let mut rows = Vec::new();
    for model in ollama.models().map_err(german::ollama)? {
        // Only this tells of those that always think.
        let judges = match ollama.judge(&model.name) {
            Ok(_) => true,
            Err(OllamaError::Cannot { .. }) => false,
            Err(e @ (OllamaError::Silent | OllamaError::TooOld(_))) => {
                return Err(german::ollama(e));
            }
            // One odd model must not hide the others.
            Err(_) => continue,
        };
        let can: Vec<&str> = [
            (judges, "bewerten"),
            (model.writes && model.sees, "Unterschriften"),
            (model.writes, "Texte"),
        ]
        .into_iter()
        .filter_map(|(can, what)| can.then_some(what))
        .collect();
        if !can.is_empty() {
            let size = format!("{:.1} GB", model.size as f64 / 1e9).replace('.', ",");
            rows.push((model.name, size, can.join(", ")));
        }
    }
    if rows.is_empty() {
        return Ok(vec![
            "In Ollama ist kein Modell, das bei einem Buch helfen kann. Eines holen, zum \
             Beispiel: ollama pull gemma4:31b"
                .to_owned(),
        ]);
    }
    let width = rows.iter().map(|(name, ..)| name.chars().count()).max();
    let width = width.unwrap_or_default();
    Ok(rows
        .into_iter()
        .map(|(name, size, can)| format!("{name:width$}  {size:>8}  {can}"))
        .collect())
}
