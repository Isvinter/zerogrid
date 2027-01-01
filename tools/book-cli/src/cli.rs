//! What the program is called with. Help and errors are German, so the texts
//! of clap are replaced.

use std::path::PathBuf;

use clap::error::{ContextKind, ErrorKind};
use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};
use core_book::Amount;
use core_book::calendar::Land;

use crate::german;

mod review;

pub use review::{ReviewArgs, ReviewModelArgs, ReviewTextArgs};

const HELP: &str = "{about}\n\nAufruf: {usage}\n\n{all-args}";
const HEADING: &str = "Angaben";

#[derive(Parser)]
#[command(
    name = "book-cli",
    about = "Macht aus Fotos, Tracks und Notizen ein Fotobuch, einen Fotokalender oder den Rückblick auf ein Jahr als PDF.",
    override_usage = "book-cli folder <ORDNER> -o <BUCH.PDF>\n        \
        book-cli tours --data <KOPIE> --tour <ID ODER NAME> -o <BUCH.PDF>\n        \
        book-cli tours --data <KOPIE> --list\n        \
        book-cli calendar <ORDNER> --begin <JAHR-MONAT> -o <KALENDER.PDF>\n        \
        book-cli rueckblick --data <KOPIE> --jahr <JAHR> --art <ART> -o <RUECKBLICK.PDF>\n        \
        book-cli rueckblick-text --work <ORDNER> --kapitel <NUMMER>\n        \
        book-cli models",
    help_template = HELP,
    subcommand_help_heading = "Befehle",
    next_help_heading = HEADING,
    disable_help_flag = true,
    disable_help_subcommand = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
    /// Zeigt diese Hilfe
    #[arg(short, long, global = true, action = ArgAction::Help)]
    help: Option<bool>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Buch aus einem Ordner mit Fotos, GPX-Dateien und Textnotizen
    #[command(
        override_usage = "book-cli folder <ORDNER> -o <BUCH.PDF> [ANGABEN]",
        help_template = HELP,
        next_help_heading = HEADING
    )]
    Folder {
        /// Ordner mit den Fotos; Unterordner zählen nicht mit
        #[arg(value_name = "ORDNER")]
        folder: PathBuf,
        #[command(flatten)]
        book: BookArgs,
    },
    /// Buch aus Touren in einer Kopie des Datenordners von Base
    #[command(
        override_usage = "book-cli tours --data <KOPIE> --tour <ID ODER NAME> -o <BUCH.PDF> [ANGABEN]\n        \
            book-cli tours --data <KOPIE> --list",
        help_template = HELP,
        next_help_heading = HEADING
    )]
    Tours {
        /// Kopie des Datenordners; das Öffnen kann ihre Datenbank ändern
        #[arg(long, value_name = "KOPIE")]
        data: PathBuf,
        /// Tour für das Buch, mit ID oder Name; mehrmals möglich
        #[arg(long = "tour", value_name = "ID ODER NAME", conflicts_with = "list")]
        tours: Vec<String>,
        /// Konto, dessen Touren gemeint sind
        #[arg(long, value_name = "NAME")]
        login: Option<String>,
        /// Nimmt auch Fotos von Tagen mit, an denen die Tour nicht war
        #[arg(long)]
        other_days: bool,
        /// Zeigt nur alle Touren: ID, Datum, Name, Zahl der Fotos
        #[arg(long)]
        list: bool,
        #[command(flatten)]
        book: BookArgs,
    },
    /// Wandkalender mit zwölf Monaten aus einem Ordner mit Fotos
    #[command(
        override_usage = "book-cli calendar <ORDNER> --begin <JAHR-MONAT> -o <KALENDER.PDF> [ANGABEN]",
        help_template = HELP,
        next_help_heading = HEADING
    )]
    Calendar(CalendarArgs),
    /// Rückblick auf ein Jahr aus einer Kopie des Datenordners von Base
    #[command(
        name = "rueckblick",
        override_usage = "book-cli rueckblick --data <KOPIE> --jahr <JAHR> --art <ART> -o <RUECKBLICK.PDF> [ANGABEN]\n        \
            book-cli rueckblick --data <KOPIE> --jahr <JAHR> --art <ART> --liste",
        help_template = HELP,
        next_help_heading = HEADING
    )]
    Review(ReviewArgs),
    /// Schreibt den Text eines Kapitels zur Probe neu; am Rückblick ändert sich nichts
    #[command(
        name = "rueckblick-text",
        override_usage = "book-cli rueckblick-text --work <ORDNER> --kapitel <NUMMER> [ANGABEN]",
        help_template = HELP,
        next_help_heading = HEADING
    )]
    ReviewText(ReviewTextArgs),
    /// Zeigt die Modelle in Ollama: Name, Größe und was sie für ein Buch können
    #[command(
        override_usage = "book-cli models [ANGABEN]",
        help_template = HELP,
        next_help_heading = HEADING
    )]
    Models {
        /// Adresse von Ollama auf diesem Rechner; ohne Angabe http://127.0.0.1:11434
        #[arg(long, value_name = "ADRESSE")]
        ollama: Option<String>,
    },
}

#[derive(Args)]
pub struct BookArgs {
    /// Das PDF, das entsteht; sein Ordner muss schon da sein
    #[arg(short, long, value_name = "BUCH.PDF")]
    pub output: Option<PathBuf>,
    /// Fotos je Tag: kurz (höchstens 4), normal (8) oder viel (15); ohne Angabe normal
    #[arg(
        long,
        value_name = "UMFANG",
        default_value = "normal",
        hide_default_value = true,
        hide_possible_values = true
    )]
    pub amount: AmountArg,
    /// Zum Drucken: 3 mm Beschnitt und Fotos bis 300 dpi
    #[arg(long)]
    pub print: bool,
    /// Schreibt auch jede Seite als Bild in diesen neuen oder leeren Ordner
    #[arg(long, value_name = "ORDNER")]
    pub png: Option<PathBuf>,
    /// Behält book.json, die Kopien der Fotos und die Noten eines Modells in diesem neuen oder leeren Ordner; bricht der Aufruf ab, macht derselbe damit weiter
    #[arg(long, value_name = "ORDNER")]
    pub keep: Option<PathBuf>,
    /// Titel des Buchs statt des vorgeschlagenen
    #[arg(long, value_name = "TEXT")]
    pub title: Option<String>,
    /// Ersetzt ein PDF, das es schon gibt
    #[arg(long)]
    pub force: bool,
    #[command(flatten)]
    pub models: ModelArgs,
}

#[derive(Args)]
pub struct CalendarArgs {
    /// Ordner mit den Fotos; Unterordner zählen nicht mit
    #[arg(value_name = "ORDNER")]
    pub folder: PathBuf,
    /// Der erste Monat, zum Beispiel 2028-01
    #[arg(long, value_name = "JAHR-MONAT", value_parser = month)]
    pub begin: (i32, u8),
    /// Das PDF, das entsteht; sein Ordner muss schon da sein
    #[arg(short, long, value_name = "KALENDER.PDF")]
    pub output: Option<PathBuf>,
    /// Bundesland für die Feiertage, zum Beispiel bayern; ohne Angabe keine Feiertage
    #[arg(long, value_name = "LAND", value_parser = land)]
    pub land: Option<Land>,
    /// JSON-Datei mit Geburtstagen und eigenen Tagen; wie sie aussieht, steht in docs/KOMMANDOZEILE.md
    #[arg(long, value_name = "DATEI")]
    pub days: Option<PathBuf>,
    /// Modell AuraFace, um Gesichter zu finden; sie bleiben auf diesem Rechner
    #[arg(long, value_name = "AURAFACE.ONNX")]
    pub faces: Option<PathBuf>,
    /// Nummer einer Person, die vorkommen soll; mehrmals möglich, ohne Angabe zählen alle gleich
    #[arg(long = "person", value_name = "NUMMER", value_parser = person, requires = "faces")]
    pub persons: Vec<usize>,
    /// Schreibt auch jedes Blatt als Bild in diesen neuen oder leeren Ordner
    #[arg(long, value_name = "ORDNER")]
    pub sheets: Option<PathBuf>,
    /// Behält Kopien, Gesichter und Noten in diesem Ordner; ein zweiter Aufruf macht damit weiter
    #[arg(long, value_name = "ORDNER")]
    pub work: Option<PathBuf>,
    /// Ersetzt ein PDF, das es schon gibt
    #[arg(long)]
    pub force: bool,
    /// Modell in Ollama, das die Fotos bewertet; ohne Angabe gemma4:31b
    #[arg(
        long,
        value_name = "NAME",
        default_value = "gemma4:31b",
        hide_default_value = true
    )]
    pub model: String,
    /// Fragt kein Modell; es zählt, was sich messen lässt
    #[arg(long, conflicts_with_all = ["model", "ollama"])]
    pub plain: bool,
    /// Adresse von Ollama auf diesem Rechner; ohne Angabe http://127.0.0.1:11434
    #[arg(long, value_name = "ADRESSE")]
    pub ollama: Option<String>,
}

fn month(text: &str) -> Result<(i32, u8), String> {
    let digits = |part: &str, len: usize| {
        let right = part.len() == len && part.bytes().all(|b| b.is_ascii_digit());
        right.then(|| part.parse::<u16>().ok()).flatten()
    };
    let parts = text.split_once('-');
    let parts = parts.and_then(|(year, month)| Some((digits(year, 4)?, digits(month, 2)?)));
    parts
        .filter(|(year, month)| *year > 0 && (1..=12).contains(month))
        .map(|(year, month)| (year.into(), month as u8))
        .ok_or_else(|| "Gemeint sind Jahr und Monat, zum Beispiel 2028-01".to_owned())
}

/// With "ü" or "ue", as one likes.
fn land(text: &str) -> Result<Land, String> {
    let plain = |text: &str| {
        let text = text.to_lowercase();
        let text = text.replace('ä', "ae").replace('ö', "oe");
        text.replace('ü', "ue").replace(' ', "-")
    };
    let mut lands = Land::ALL.into_iter();
    let found = lands.find(|land| plain(land.german()) == plain(text));
    found.ok_or_else(|| {
        "Es muss ein Bundesland sein, zum Beispiel bayern oder nordrhein-westfalen".to_owned()
    })
}

fn person(text: &str) -> Result<usize, String> {
    let number = text.parse().ok().filter(|number| *number > 0);
    number.ok_or_else(|| "Die Personen haben Nummern ab 1".to_owned())
}

/// Without any of them no model is asked.
#[derive(Args)]
#[command(
    next_help_heading = "Mit einem Modell in Ollama; Fotos und Notizen bleiben auf diesem Rechner"
)]
pub struct ModelArgs {
    /// Ein Modell für alles: Fotos bewerten, Unterschriften und Texte schreiben
    #[arg(long, value_name = "NAME")]
    pub model: Option<String>,
    /// Modell, das die Fotos bewertet; geht vor --model
    #[arg(long, value_name = "NAME")]
    pub judge_model: Option<String>,
    /// Modell für die Unterschriften der Fotos; geht vor --model
    #[arg(long, value_name = "NAME")]
    pub caption_model: Option<String>,
    /// Modell für Tagestexte, Zitate und den Titel; geht vor --model
    #[arg(long, value_name = "NAME")]
    pub text_model: Option<String>,
    /// Wie frei geschrieben wird, von 0 bis 2; ohne Angabe 0.5, bei Unterschriften 0.2; gilt nicht fürs Bewerten
    #[arg(long, value_name = "ZAHL", value_parser = temperature, allow_negative_numbers = true)]
    pub temperature: Option<f32>,
    /// Adresse von Ollama auf diesem Rechner; ohne Angabe http://127.0.0.1:11434
    #[arg(long, value_name = "ADRESSE")]
    pub ollama: Option<String>,
}

/// Also with a comma, as Germans write it.
fn temperature(text: &str) -> Result<f32, String> {
    let number = text.replace(',', ".").parse().ok();
    number
        .filter(|number| (0.0..=2.0).contains(number))
        .ok_or_else(|| "Es muss eine Zahl von 0 bis 2 sein, zum Beispiel 0.7".to_owned())
}

#[derive(Clone, Copy, ValueEnum)]
pub enum AmountArg {
    Kurz,
    Normal,
    Viel,
}

impl From<AmountArg> for Amount {
    fn from(amount: AmountArg) -> Amount {
        match amount {
            AmountArg::Kurz => Amount::Short,
            AmountArg::Normal => Amount::Normal,
            AmountArg::Viel => Amount::Many,
        }
    }
}

/// The call, or what is wrong with it. Asked for help, clap ends the program.
pub fn parse() -> Result<Cli, String> {
    Cli::try_parse().map_err(|error| {
        if error.kind() == ErrorKind::DisplayHelp {
            error.exit();
        }
        format!("{} Hilfe: {}", explained(&error), german::HELP)
    })
}

fn explained(error: &clap::Error) -> String {
    let named = |kind| error.get(kind).map(|value| value.to_string());
    let argument = named(ContextKind::InvalidArg).unwrap_or_default();
    match error.kind() {
        ErrorKind::UnknownArgument => format!("Die Angabe „{argument}“ gibt es nicht."),
        ErrorKind::InvalidSubcommand => {
            let command = named(ContextKind::InvalidSubcommand).unwrap_or_default();
            format!(
                "Den Befehl „{command}“ gibt es nicht, nur „folder“, „tours“, „calendar“, „rueckblick“, „rueckblick-text“ und „models“."
            )
        }
        ErrorKind::MissingSubcommand | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            "Es fehlt der Befehl: „folder“, „tours“, „calendar“, „rueckblick“, „rueckblick-text“ oder „models“."
                .to_owned()
        }
        ErrorKind::MissingRequiredArgument => format!("Es fehlt: {argument}."),
        ErrorKind::InvalidValue => match named(ContextKind::InvalidValue) {
            Some(value) if !value.is_empty() => {
                format!("„{value}“ passt nicht zu {argument}.")
            }
            _ => format!("Nach {argument} fehlt etwas."),
        },
        ErrorKind::ValueValidation => {
            let value = named(ContextKind::InvalidValue).unwrap_or_default();
            let why = std::error::Error::source(error).map(ToString::to_string);
            let why = why.unwrap_or_default();
            format!("„{value}“ passt nicht zu {argument}. {why}.")
        }
        ErrorKind::ArgumentConflict => match named(ContextKind::PriorArg) {
            Some(prior) if prior != argument => {
                format!("{argument} geht nicht zusammen mit {prior}.")
            }
            _ => format!("{argument} darf nur einmal dastehen."),
        },
        _ => "Der Aufruf stimmt nicht.".to_owned(),
    }
}
