//! What a review is asked for with.

use std::path::PathBuf;

use clap::{Args, ValueEnum};
use core_book::review::{Extent, ReviewKind};

use super::person;

#[derive(Args)]
pub struct ReviewArgs {
    /// Kopie des Datenordners; das Öffnen kann ihre Datenbank ändern
    #[arg(long, value_name = "KOPIE")]
    pub data: PathBuf,
    /// Das Jahr, zum Beispiel 2025
    #[arg(long, value_name = "JAHR", value_parser = year)]
    pub jahr: i32,
    /// Was hineinkommt: outdoor, familie oder gemischt
    #[arg(long, value_name = "ART", hide_possible_values = true)]
    pub art: KindArg,
    /// Das PDF, das entsteht; sein Ordner muss schon da sein
    #[arg(short, long, value_name = "RUECKBLICK.PDF")]
    pub output: Option<PathBuf>,
    /// Zeigt nur die Gliederung und die Nummern von Kapiteln, Personen und Fotoordnern
    #[arg(long, conflicts_with_all = ["output", "druck", "seiten", "work"])]
    pub liste: bool,
    /// Seiten: knapp (etwa 20), normal (40) oder ausfuehrlich (60); ohne Angabe normal
    #[arg(
        long,
        value_name = "UMFANG",
        default_value = "normal",
        hide_default_value = true,
        hide_possible_values = true
    )]
    pub umfang: ExtentArg,
    /// Titel auf dem Deckblatt; ohne Angabe das Jahr
    #[arg(long, value_name = "TEXT")]
    pub titel: Option<String>,
    /// Zeile unter dem Titel; ohne Angabe „Unterwegs“
    #[arg(long, value_name = "TEXT")]
    pub darunter: Option<String>,
    /// Nummer einer Person, deren Fotos vorgehen; mehrmals möglich
    #[arg(long = "person", value_name = "NUMMER", value_parser = person)]
    pub persons: Vec<usize>,
    /// Nummer eines Fotoordners, dessen Fotos alle als draußen zählen; mehrmals möglich
    #[arg(long = "ordner-outdoor", value_name = "NUMMER", value_parser = folder)]
    pub folders: Vec<usize>,
    /// Textdatei mit Stichworten für die Kapiteltexte, je Zeile „Kapitelnummer: Text“
    #[arg(long, value_name = "DATEI")]
    pub stichworte: Option<PathBuf>,
    /// Konto, dessen Touren und Fotos gemeint sind
    #[arg(long, value_name = "NAME")]
    pub login: Option<String>,
    /// Zum Drucken: 3 mm Beschnitt und Fotos bis 300 dpi, am Ende leere Seiten bis zum Vielfachen von vier
    #[arg(long)]
    pub druck: bool,
    /// Schreibt auch jede Seite als Bild in diesen neuen oder leeren Ordner
    #[arg(long, value_name = "ORDNER")]
    pub seiten: Option<PathBuf>,
    /// Behält Kopien, Noten und Texte in diesem Ordner; ein zweiter Aufruf macht damit weiter
    #[arg(long, value_name = "ORDNER")]
    pub work: Option<PathBuf>,
    /// Ersetzt ein PDF, das es schon gibt
    #[arg(long)]
    pub force: bool,
    #[command(flatten)]
    pub modelle: ReviewModelArgs,
    /// Fragt kein Modell: Es zählt, was sich messen lässt, und die Texte bleiben schlicht
    #[arg(long, conflicts_with_all = ["foto_modell", "text_modell", "ollama"])]
    pub ohne_modell: bool,
}

#[derive(Args)]
pub struct ReviewModelArgs {
    /// Modell in Ollama, das die Fotos bewertet und die Texte prüft; ohne Angabe gemma4:31b
    #[arg(
        long,
        value_name = "NAME",
        default_value = "gemma4:31b",
        hide_default_value = true
    )]
    pub foto_modell: String,
    /// Modell in Ollama, das die Kapiteltexte schreibt; ohne Angabe gemma4:31b
    #[arg(
        long,
        value_name = "NAME",
        default_value = "gemma4:31b",
        hide_default_value = true
    )]
    pub text_modell: String,
    /// Adresse von Ollama auf diesem Rechner; ohne Angabe http://127.0.0.1:11434
    #[arg(long, value_name = "ADRESSE")]
    pub ollama: Option<String>,
}

#[derive(Args)]
pub struct ReviewTextArgs {
    /// Arbeitsordner eines fertigen Rückblicks, wie ihn „rueckblick --work“ zurücklässt
    #[arg(long, value_name = "ORDNER")]
    pub work: PathBuf,
    /// Nummer des Kapitels, wie in „rueckblick --liste“
    #[arg(long, value_name = "NUMMER", value_parser = chapter)]
    pub kapitel: usize,
    /// Textdatei mit dem, was am neuen Text anders sein soll, höchstens 300 Zeichen
    #[arg(long, value_name = "DATEI")]
    pub wunsch: Option<PathBuf>,
    #[command(flatten)]
    pub modelle: ReviewModelArgs,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum KindArg {
    Outdoor,
    Familie,
    Gemischt,
}

impl From<KindArg> for ReviewKind {
    fn from(kind: KindArg) -> ReviewKind {
        match kind {
            KindArg::Outdoor => ReviewKind::Outdoor,
            KindArg::Familie => ReviewKind::Family,
            KindArg::Gemischt => ReviewKind::Mixed,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
pub enum ExtentArg {
    Knapp,
    Normal,
    #[value(alias = "ausführlich")]
    Ausfuehrlich,
}

impl From<ExtentArg> for Extent {
    fn from(extent: ExtentArg) -> Extent {
        match extent {
            ExtentArg::Knapp => Extent::Short,
            ExtentArg::Normal => Extent::Normal,
            ExtentArg::Ausfuehrlich => Extent::Long,
        }
    }
}

fn year(text: &str) -> Result<i32, String> {
    let digits = text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit());
    let year = text.parse().ok().filter(|year| digits && *year > 0);
    year.ok_or_else(|| "Gemeint ist ein Jahr, zum Beispiel 2025".to_owned())
}

fn folder(text: &str) -> Result<usize, String> {
    let number = text.parse().ok().filter(|number| *number > 0);
    number.ok_or_else(|| "Die Fotoordner haben Nummern ab 1".to_owned())
}

fn chapter(text: &str) -> Result<usize, String> {
    let number = text.parse().ok().filter(|number| *number > 0);
    number.ok_or_else(|| "Die Kapitel haben Nummern ab 1".to_owned())
}
