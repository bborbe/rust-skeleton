use std::process::ExitCode;

use clap::Parser;
use rust_skeleton::config::{Config, RawConfig};
use rust_skeleton::{logging, server};
use tokio::runtime::Runtime;
use tracing::level_filters::LevelFilter;

fn main() -> ExitCode {
    let raw = match RawConfig::try_parse() {
        Ok(raw) => raw,
        // `--help` arrives here as well.
        Err(error) if !error.use_stderr() => {
            print!("{error}");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            logging::init(LevelFilter::INFO);
            tracing::error!(problem = %error, "invalid configuration");
            return ExitCode::FAILURE;
        }
    };
    let config = match Config::try_from(raw) {
        Ok(config) => config,
        Err(problems) => {
            logging::init(LevelFilter::INFO);
            for problem in problems {
                tracing::error!(%problem, "invalid configuration");
            }
            return ExitCode::FAILURE;
        }
    };
    logging::init(config.log_level);

    let runtime = match Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            tracing::error!(%error, "cannot start the runtime");
            return ExitCode::FAILURE;
        }
    };
    let result = runtime.block_on(server::run(config));
    // Dropping the runtime would wait for blocking tasks, possibly forever.
    runtime.shutdown_background();
    match result {
        Ok(()) => {
            tracing::info!("shutdown complete");
            ExitCode::SUCCESS
        }
        Err(error) => {
            tracing::error!(%error, "exiting");
            ExitCode::FAILURE
        }
    }
}
