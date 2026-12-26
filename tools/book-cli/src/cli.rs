//! What the program is called with. Help and errors are German, so the texts
//! of clap are replaced.

use std::path::PathBuf;

use clap::error::{ContextKind, ErrorKind};
use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};
use core_book::Amount;

const HELP: &str = "{about}\n\nAufruf: {usage}\n\n{all-args}";
const HEADING: &str = "Angaben";

#[derive(Parser)]
#[command(
    name = "book-cli",
    about = "Macht aus Fotos, Tracks und Notizen ein Fotobuch als PDF.",
    override_usage = "book-cli folder <ORDNER> -o <BUCH.PDF>\n        \
        book-cli tours --data <KOPIE> --tour <ID ODER NAME> -o <BUCH.PDF>\n        \
        book-cli tours --data <KOPIE> --list",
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
    /// Behält book.json und die Kopien der Fotos in diesem neuen oder leeren Ordner
    #[arg(long, value_name = "ORDNER")]
    pub keep: Option<PathBuf>,
    /// Titel des Buchs statt des vorgeschlagenen
    #[arg(long, value_name = "TEXT")]
    pub title: Option<String>,
    /// Ersetzt ein PDF, das es schon gibt
    #[arg(long)]
    pub force: bool,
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
        format!("{} Hilfe: book-cli --help", explained(&error))
    })
}

fn explained(error: &clap::Error) -> String {
    let named = |kind| error.get(kind).map(|value| value.to_string());
    let argument = named(ContextKind::InvalidArg).unwrap_or_default();
    match error.kind() {
        ErrorKind::UnknownArgument => format!("Die Angabe „{argument}“ gibt es nicht."),
        ErrorKind::InvalidSubcommand => {
            let command = named(ContextKind::InvalidSubcommand).unwrap_or_default();
            format!("Den Befehl „{command}“ gibt es nicht, nur „folder“ und „tours“.")
        }
        ErrorKind::MissingSubcommand | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            "Es fehlt der Befehl: „folder“ oder „tours“.".to_owned()
        }
        ErrorKind::MissingRequiredArgument => format!("Es fehlt: {argument}."),
        ErrorKind::InvalidValue => match named(ContextKind::InvalidValue) {
            Some(value) if !value.is_empty() => {
                format!("„{value}“ passt nicht zu {argument}.")
            }
            _ => format!("Nach {argument} fehlt etwas."),
        },
        ErrorKind::ArgumentConflict => match named(ContextKind::PriorArg) {
            Some(prior) if prior != argument => {
                format!("{argument} geht nicht zusammen mit {prior}.")
            }
            _ => format!("{argument} darf nur einmal dastehen."),
        },
        _ => "Der Aufruf stimmt nicht.".to_owned(),
    }
}
