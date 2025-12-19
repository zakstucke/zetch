#![warn(clippy::disallowed_types)]
#![allow(clippy::type_complexity)]

use colored::Colorize;

mod arg_matcher;
mod args;
mod coerce;
mod config;
mod custom_exts;
mod error;
mod init;
mod prelude;
mod read_write;
mod render;
mod replace_matcher;
mod run;
mod run_clap_command;
mod state;
mod utils;
mod var;

use prelude::*;
use rootcause::{
    handlers::{AttachmentFormattingPlacement, AttachmentFormattingStyle, FormattingFunction},
    hooks::formatting_overrides::attachment::{
        AttachmentFormattingOverride, register_attachment_hook,
    },
    report_attachment::ReportAttachmentRef,
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), i32> {
    match run::run().await {
        Ok(_) => Ok(()),
        Err(e) => {
            // if ZETCH_LOCATION env var is set, always show location:
            if std::env::var("ZETCH_LOCATION").is_err() {
                // Only include the file location and backtrace of the errors if its an internal error, if its a user error its just bloat as an expected issue.
                match e.current_context() {
                    Zerr::InternalError => {}
                    _ => {
                        register_attachment_hook::<std::panic::Location, _>(SilenceAttachmentHook);
                        register_attachment_hook::<
                            rootcause::hooks::builtin_hooks::backtrace::Backtrace,
                            _,
                        >(SilenceAttachmentHook);
                    }
                };
            }

            #[allow(clippy::print_stderr)]
            {
                eprintln!("{}", "zetch failed".red().bold());
                eprintln!("{e:?}");
            }
            Err(1)
        }
    }
}

struct SilenceAttachmentHook;

impl<A: 'static> AttachmentFormattingOverride<A> for SilenceAttachmentHook {
    fn preferred_formatting_style(
        &self,
        _attachment: ReportAttachmentRef<'_, dyn Any>,
        _report_formatting_function: FormattingFunction,
    ) -> AttachmentFormattingStyle {
        AttachmentFormattingStyle {
            placement: AttachmentFormattingPlacement::Hidden,
            function: FormattingFunction::Display,
            priority: 0,
        }
    }
}
