use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use tokio::signal::unix::{SignalKind, signal};
use zerogrid_server::ops::{UserCommand, listen_warning, lock_library, run_user_command};
use zerogrid_server::{Config, new_key, serve};

#[derive(Parser)]
#[command(version, about = "Serves ZeroGrid map packages")]
struct Cli {
    /// Configuration file.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Print a fresh random upload key.
    NewKey,
    /// Manage accounts; needs `data` in the configuration file.
    User {
        #[command(subcommand)]
        command: UserCli,
    },
}

#[derive(Subcommand)]
enum UserCli {
    /// Create a user and print an invite code and link.
    Add {
        login: String,
        /// Name shown to others; the login name if omitted.
        #[arg(long)]
        display: Option<String>,
    },
    /// Print a new invite code and link for a user.
    Invite { login: String },
    /// List users with display name, number of devices and state.
    List,
    /// Lock a user out.
    Disable { login: String },
    /// Let a locked user in again.
    Enable { login: String },
}

impl From<UserCli> for UserCommand {
    fn from(cli: UserCli) -> Self {
        match cli {
            UserCli::Add { login, display } => UserCommand::Add { login, display },
            UserCli::Invite { login } => UserCommand::Invite { login },
            UserCli::List => UserCommand::List,
            UserCli::Disable { login } => UserCommand::Disable { login },
            UserCli::Enable { login } => UserCommand::Enable { login },
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match (cli.command, cli.config) {
        (Some(Command::NewKey), _) => match new_key() {
            Ok(key) => {
                println!("{key}");
                ExitCode::SUCCESS
            }
            Err(e) => fail(&e.to_string()),
        },
        (Some(Command::User { command }), Some(path)) => {
            let result = Config::load(&path)
                .map_err(|e| e.to_string())
                .and_then(|config| {
                    run_user_command(&config, &command.into()).map_err(|e| e.to_string())
                });
            match result {
                Ok(text) => {
                    print!("{text}");
                    ExitCode::SUCCESS
                }
                Err(reason) => fail(&reason),
            }
        }
        (Some(Command::User { .. }), None) => fail("user commands need --config <file>"),
        (None, Some(path)) => match check(&path) {
            Ok(config) => {
                // Held until the process ends.
                let _lock = match lock_library(&config.library) {
                    Ok(lock) => lock,
                    Err(e) => return fail(&e.to_string()),
                };
                if let Some(warning) = listen_warning(config.listen) {
                    eprintln!("{warning}");
                }
                match run(config) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => {
                        eprintln!("zerogrid-server: {e}");
                        ExitCode::FAILURE
                    }
                }
            }
            Err(reason) => fail(&reason),
        },
        (None, None) => {
            fail("usage: zerogrid-server --config <file> | new-key | --config <file> user …")
        }
    }
}

/// Serves until SIGTERM or Ctrl-C.
fn run(config: Config) -> std::io::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(config.listen).await?;
        let mut terminate = signal(SignalKind::terminate())?;
        let shutdown = async move {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
        };
        eprintln!("zerogrid-server: listening on {}", listener.local_addr()?);
        serve(config, listener, shutdown).await?;
        eprintln!("zerogrid-server: stopped");
        Ok(())
    })
}

fn fail(reason: &str) -> ExitCode {
    eprintln!("zerogrid-server: {reason}");
    ExitCode::from(2)
}

/// Loads the configuration and makes sure the library directory is usable.
fn check(path: &Path) -> Result<Config, String> {
    let config = Config::load(path).map_err(|e| e.to_string())?;
    let library = &config.library;
    std::fs::create_dir_all(library)
        .map_err(|e| format!("cannot create library {}: {e}", library.display()))?;
    let probe = library.join(format!(".write-test-{}", std::process::id()));
    std::fs::write(&probe, b"")
        .map_err(|e| format!("library {} is not writable: {e}", library.display()))?;
    // A leftover probe file is harmless, so a failed removal is not an error.
    let _ = std::fs::remove_file(&probe);
    Ok(config)
}
