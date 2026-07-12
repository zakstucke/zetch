use clap::Parser;

use crate::{coerce::Coerce, prelude::*};

// Create the version info string, used in multiple places so need to centralize logic.
pub fn get_version_info() -> String {
    let inner = || {
        let args = std::env::args().collect::<Vec<String>>();
        let bin_path = args
            .first()
            .ok_or_else(|| {
                zerr!(
                    Error::InternalError,
                    "Failed to get binary path from args: '{:?}'.",
                    args
                )
            })?
            .clone();
        Ok::<_, Error>(format!("{} ({})", env!("CARGO_PKG_VERSION"), bin_path))
    };
    match inner() {
        Ok(s) => s,
        Err(e) => {
            format!("Failed to get version info: {e}")
        }
    }
}

#[derive(Clone, Debug, Parser)]
#[command(
    author,
    name = "zetch",
    about = "zetch: read, write and delete sections of json/yaml/toml files, preserving comments and formatting.",
    after_help = "For help with a specific command, see: `zetch help <command>`."
)]
#[command(version = get_version_info())]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
    #[clap(flatten)]
    pub log_level_args: ClapLogLevelArgs,
}

#[derive(Clone, Debug, clap::Subcommand)]
pub enum Command {
    /// Read sections of json/toml/yaml/yml files various file types from the command line, outputting in json.
    Read(ReadCommand),
    /// Put/modify sections of json/toml/yaml/yml files, preserving comments and existing formatting where possible.
    Put(PutCommand),
    /// Delete sections of json/toml/yaml/yml files, preserving comments and existing formatting where possible.
    #[clap(aliases = &["delete"])]
    Del(DelCommand),

    /// Display zetch's version
    Version {
        #[arg(long, value_enum, default_value = "text")]
        output_format: HelpFormat,
    },
}

#[derive(Parser, Debug, Clone, clap::ValueEnum)]
#[clap(rename_all = "lowercase")]
pub enum ReadOutputFormat {
    Raw,
    Json,
}

/// Shared arguments for read, put and del commands.
#[derive(Clone, Debug, clap::Args)]
pub struct FileSharedArgs {
    /// The filepath to read/modify, or the file contents as a string.
    ///
    /// When the source provided is a string,
    /// put and del will output the modified contents to stdout,
    /// rather than writing to the file.
    pub source: String,

    /// The '.' separated path from the input to read, delete or put to.
    ///
    /// E.g. 'context.env.foo.default'.
    pub content_path: String,

    /// The filetype being read, should be specified when the filetype cannot be inferred automatically.
    #[clap(long = "json", default_value = "false")]
    pub json: bool,

    /// The filetype being read, should be specified when the filetype cannot be inferred automatically.
    #[clap(long = "yaml", alias = "yml", default_value = "false")]
    pub yaml: bool,

    /// The filetype being read, should be specified when the filetype cannot be inferred automatically.
    #[clap(long = "toml", default_value = "false")]
    pub toml: bool,
}

#[derive(Clone, Debug, clap::Parser)]
pub struct ReadCommand {
    #[clap(flatten)]
    pub shared: FileSharedArgs,

    /// By default all values will be treated as strings, use this flag to coerce the value as a different type.
    #[clap(long = "coerce")]
    pub coerce: Option<Coerce>,

    /// The output format to print to stdout in.
    ///
    /// - raw (default) -> same as json except simple string output is printed without quotes, to allow for easier command chaining.
    ///
    /// - json -> json compatible output.
    #[arg(short, long, default_value = "raw")]
    pub output: ReadOutputFormat,
}

#[derive(Clone, Debug, clap::Parser)]
pub struct PutCommand {
    #[clap(flatten)]
    pub shared: FileSharedArgs,

    /// The value to write to the given path.
    ///
    /// By default treated as a string, use the --coerce flag to coerce the value as a different type.
    pub put: String,

    /// By default all values will be treated as strings, use this flag to coerce the value as a different type.
    #[clap(long = "coerce")]
    pub coerce: Option<Coerce>,
}

#[derive(Clone, Debug, clap::Parser)]
pub struct DelCommand {
    #[clap(flatten)]
    pub shared: FileSharedArgs,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum HelpFormat {
    Text,
    Json,
}

/// A simple clap argument group for controlling the log level for cli usage.
#[derive(Clone, Debug, clap::Args)]
pub struct ClapLogLevelArgs {
    /// Enable verbose logging.
    #[arg(
        short,
        long,
        global = true,
        group = "verbosity",
        help_heading = "Log levels"
    )]
    pub verbose: bool,
    /// Print diagnostics, but nothing else.
    #[arg(
        short,
        long,
        global = true,
        group = "verbosity",
        help_heading = "Log levels"
    )]
    /// Disable all logging (but still exit with status code "1" upon detecting diagnostics).
    #[arg(
        short,
        long,
        global = true,
        group = "verbosity",
        help_heading = "Log levels"
    )]
    pub silent: bool,
}
