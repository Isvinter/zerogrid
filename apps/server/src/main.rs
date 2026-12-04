use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use tokio::signal::unix::{SignalKind, signal};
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
        (None, Some(path)) => match check(&path) {
            Ok(config) => match run(config) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("zerogrid-server: {e}");
                    ExitCode::FAILURE
                }
            },
            Err(reason) => fail(&reason),
        },
        (None, None) => fail("usage: zerogrid-server --config <file> | new-key"),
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
