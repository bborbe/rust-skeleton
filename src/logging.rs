//! JSON lines: what log aggregators parse and `kubectl logs | jq` reads.

use std::io;
use std::panic;

use tracing::Level;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::fmt::writer::MakeWriterExt;

/// Installs the global logger. Call it once, from `main`.
pub fn init(level: LevelFilter) {
    // error/warn go to stderr, the rest to stdout, so that the stream
    // separation of `kubectl logs` stays useful.
    let writer = io::stderr.with_max_level(Level::WARN).or_else(io::stdout);
    tracing_subscriber::fmt()
        .json()
        .flatten_event(true)
        .with_max_level(level)
        .with_writer(writer)
        .init();

    // The default hook prints plain text, which breaks a JSON log stream.
    panic::set_hook(Box::new(|info| {
        tracing::error!(panic = %info, "panic");
    }));
}
