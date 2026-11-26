// === AUTOBLOCK START: FLAGS ===
#![warn(clippy::pedantic)]
#![warn(clippy::nursery)]
#![warn(clippy::cargo)]
#![allow(clippy::type_complexity)]
#![allow(clippy::module_inception)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::option_if_let_else)]
#![allow(clippy::uninlined_format_args)]
#![allow(clippy::significant_drop_tightening)]
#![allow(clippy::items_after_statements)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::multiple_crate_versions)]
#![allow(clippy::cast_possible_truncation)]
#![allow(clippy::cast_sign_loss)]
#![allow(clippy::cast_possible_wrap)]
#![allow(clippy::cast_precision_loss)]
#![allow(clippy::cast_lossless)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]
#![allow(clippy::too_long_first_doc_paragraph)]
#![allow(clippy::must_use_candidate)]
#![allow(clippy::return_self_not_must_use)]
#![allow(clippy::future_not_send)]
#![allow(unknown_lints, clippy::unused_async_trait_impl)]
#![allow(clippy::similar_names)]
#![allow(clippy::unnecessary_wraps)]
#![allow(clippy::unused_self)]
#![allow(clippy::used_underscore_binding)]
#![allow(clippy::used_underscore_items)]
#![allow(clippy::assert_is_empty)]
#![allow(clippy::redundant_pub_crate)]
#![allow(async_fn_in_trait)]
#![cfg_attr(all(doc, CHANNEL_NIGHTLY), feature(doc_cfg))]
// === AUTOBLOCK END: FLAGS ===

use colored::Colorize;

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    match zetch::run().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", "zetch failed".red().bold());
            eprintln!("{e:?}");
            std::process::ExitCode::FAILURE
        }
    }
}
