use std::str::FromStr;

use clap::Parser;
use tracing::Level;
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

use crate::{arg_matcher::arg_matcher, args, prelude::*};

pub async fn run() -> Result<(), Error> {
    let args = args::Args::parse_from(std::env::args());

    // Setup logging:
    if args.log_level_args.verbose {
        tracing_subscriber::registry()
            .with(
                fmt::layer()
                    .with_level(true)
                    .with_target(false)
                    .with_file(true)
                    .with_line_number(true)
                    .with_ansi(true),
            )
            .with(EnvFilter::from_str(Level::TRACE.as_str()).context(Error::InternalError)?)
            .init();
    } else if !args.log_level_args.silent {
        // Read, put and del subcommands write their result to stdout, so only show error!() in default mode:
        tracing_subscriber::registry()
            .with(
                fmt::layer()
                    .with_level(true)
                    .with_target(false)
                    .with_file(false)
                    .with_line_number(false)
                    .without_time()
                    .with_ansi(true),
            )
            .with(EnvFilter::from_str(Level::ERROR.as_str()).context(Error::InternalError)?)
            .init();
    }

    arg_matcher(args).await
}
