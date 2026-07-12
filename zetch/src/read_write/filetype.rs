use std::fmt::Write;

use strum::IntoEnumIterator;

use super::source::Source;
use crate::{args::FileSharedArgs, prelude::*};

/// Supported filetypes to process.
#[derive(Debug, strum::EnumIter, Copy, Clone, PartialEq, Eq, Hash)]
pub enum FileType {
    Json,
    Yaml,
    Toml,
}

impl core::fmt::Display for FileType {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Json => "json",
            Self::Yaml => "yaml",
            Self::Toml => "toml",
        })
    }
}

impl core::str::FromStr for FileType {
    type Err = crate::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_extension(s)
            .ok_or_else(|| zerr!(Error::FileCmdUsageError, "Unknown filetype: '{}'.", s))
    }
}

pub static VALID_FILE_EXTS_AND_OPTS: &[&str] = &["json", "yaml", "yml", "toml"];

impl FileType {
    /// Map a file extension (without the leading dot) to its [`FileType`], if supported.
    #[must_use]
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext {
            "json" => Some(Self::Json),
            "yaml" | "yml" => Some(Self::Yaml),
            "toml" => Some(Self::Toml),
            _ => None,
        }
    }

    /// Infer the filetype from an optional path (via its extension) and, failing that,
    /// by attempting to parse `contents` with each supported parser.
    ///
    /// Errors if the extension is unknown and either zero or multiple parsers accept the
    /// contents (in which case the caller should specify the filetype explicitly).
    pub fn infer(path: Option<&std::path::Path>, contents: &str) -> Result<Self, Error> {
        if let Some(ft) = path
            .and_then(std::path::Path::extension)
            .and_then(std::ffi::OsStr::to_str)
            .and_then(Self::from_extension)
        {
            return Ok(ft);
        }

        // Fall back to trying every parser, requiring exactly one to accept the contents:
        let mut matched = None;
        let mut num_succ = 0;
        for ft in Self::iter() {
            if ft.validate_file(contents).is_ok() {
                num_succ += 1;
                matched = Some(ft);
            }
        }

        match num_succ {
            1 => Ok(matched.expect("Exactly one parser succeeded.")),
            0 => Err(zerr!(
                Error::FileCmdUsageError,
                "Filetype could not be inferred: parsing failed using all filetype parsers."
            )),
            _ => Err(zerr!(
                Error::FileCmdUsageError,
                "Filetype could not be inferred: multiple filetype parsers can decode the contents. Specify the filetype explicitly."
            )),
        }
    }

    pub fn validate_file(self, contents: &str) -> Result<(), Error> {
        match self {
            Self::Json => {
                // Using fjson rather than serde to allow c-style comments in json files:
                fjson::ast::parse(contents)
                    .context(Error::FileSyntaxError)
                    .attach_with(|| "Invalid Json.")?;
            }
            Self::Yaml => {
                serde_yaml::from_str::<serde_json::Value>(contents)
                    .context(Error::FileSyntaxError)
                    .attach_with(|| "Invalid Yaml.")?;
            }
            Self::Toml => {
                toml::from_str::<toml::Value>(contents)
                    .context(Error::FileSyntaxError)
                    .attach_with(|| "Invalid Toml.")?;
            }
        }

        Ok(())
    }
}

pub fn valid_ft_opts_str() -> String {
    let mut s = String::new();
    for (index, ft) in VALID_FILE_EXTS_AND_OPTS.iter().enumerate() {
        if index == VALID_FILE_EXTS_AND_OPTS.len() - 1 {
            let _ = write!(s, "or '--{ft}'");
        } else {
            let _ = write!(s, "'--{ft}', ");
        }
    }
    s
}

/// Infers the filetype and validates the file is readable as that type.
pub fn get_filetype(
    sargs: &FileSharedArgs,
    file_contents: &str,
    source: &Source,
) -> Result<FileType, Error> {
    let ft = if [sargs.json, sargs.yaml, sargs.toml]
        .iter()
        .filter(|x| **x)
        .count()
        > 1
    {
        return Err(zerr!(
            Error::FileCmdUsageError,
            "Only one of {} can be specified.",
            valid_ft_opts_str()
        ));
    } else if sargs.json {
        FileType::Json
    } else if sargs.yaml {
        FileType::Yaml
    } else if sargs.toml {
        FileType::Toml
    } else {
        // No specific given, need to infer:

        // First try to infer from the file extension:
        let maybe_ft = if let Some(ext) = source.file_ext() {
            let ext = ext.to_str().ok_or_else(|| {
                zerr_int!(
                    "Could not read file extension for file: '{}'.",
                    if let Some(fp) = source.filepath() {
                        fp.display().to_string()
                    } else {
                        "(contents passed in from command line)".to_string()
                    }
                )
            })?;

            match ext {
                "json" => Some(FileType::Json),
                "yaml" | "yml" => Some(FileType::Yaml),
                "toml" => Some(FileType::Toml),
                _ => None,
            }
        } else {
            None
        };

        if let Some(ft) = maybe_ft {
            ft
        } else {
            // Try and decode with each of the filetypes, storing any syntax errors:
            // If more than one matches or none match, raise error:
            let mut results: Vec<(FileType, Option<Error>)> = vec![];
            for ft in FileType::iter() {
                let res = ft.validate_file(file_contents);
                results.push((ft, res.err()));
            }

            let num_succ = results.iter().filter(|(_, err)| err.is_none()).count();
            if num_succ == 1 {
                // Only one succeeded, we can be pretty sure its the correct filetype
                // Return the ft that succeeded:
                results
                    .into_iter()
                    .find(|(_, err)| err.is_none())
                    .unwrap()
                    .0
            } else {
                // Either none or more than one matched, raise error:
                let mut report = zerr!(
                    Error::FileCmdUsageError,
                    "{}",
                    if num_succ == 0 {
                        "Filetype could not be inferred automatically when file extension is unknown, parsing failed using all filetype parsers.".to_string()
                    } else {
                        format!(
                            "Filetype could not be inferred automatically when file extension is unknown, multiple filetype parsers can decode the contents.\nSpecify e.g. {} to disambiguate.",
                            valid_ft_opts_str()
                        )
                    }
                );

                for (ft, maybe_err) in results {
                    report = report.attach(format!(
                        "{:?}: {}",
                        ft,
                        if let Some(err) = maybe_err {
                            format!("parsing failed: {err:?}")
                        } else {
                            "valid".to_string()
                        }
                    ));
                }

                return Err(report);
            }
        }
    };

    // Make sure contents valid for filetype (some of the above branches don't check the file):
    ft.validate_file(file_contents)?;

    Ok(ft)
}
