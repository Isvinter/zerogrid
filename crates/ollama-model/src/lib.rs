//! Judges photos and writes texts for books with an Ollama on this computer.
//! Photos and notes are private: only a loopback address is ever asked, never
//! through a proxy, and models that Ollama passes on to the net are refused.

mod client;
mod describer;
mod judge;
mod proof;
#[cfg(any(test, feature = "test-server"))]
pub mod server;
mod suggest;
mod writer;

pub use client::{DEFAULT_ADDRESS, Lack, Model, Ollama, OllamaError};
pub use suggest::{Roles, suggest};
