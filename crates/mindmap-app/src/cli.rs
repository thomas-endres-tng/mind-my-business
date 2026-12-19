//! Command-line argument parsing and help/version output.

use std::ffi::OsString;
use std::path::PathBuf;

pub const BIN_NAME: &str = "mind-my-business";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    Run { file: Option<PathBuf> },
    Help,
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliError {
    pub message: String,
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for CliError {}

pub fn parse_args<I: IntoIterator<Item = OsString>>(args: I) -> Result<CliAction, CliError> {
    let mut iter = args.into_iter();
    let _program = iter.next();
    let mut file: Option<PathBuf> = None;
    let mut help = false;
    let mut version = false;
    let mut options_ended = false;

    for arg in iter {
        let lossy = arg.to_string_lossy();
        if !options_ended {
            match lossy.as_ref() {
                "--" => {
                    options_ended = true;
                    continue;
                }
                "-h" | "--help" => {
                    help = true;
                    continue;
                }
                "-V" | "--version" => {
                    version = true;
                    continue;
                }
                option if option.starts_with('-') && option != "-" => {
                    return Err(CliError {
                        message: format!("unknown option `{option}`\n\n{}", usage()),
                    });
                }
                _ => {}
            }
        }
        if file.is_some() {
            return Err(CliError {
                message: format!(
                    "expected at most one file argument, but received another: `{lossy}`\n\n{}",
                    usage()
                ),
            });
        }
        file = Some(PathBuf::from(arg));
    }
    if help {
        return Ok(CliAction::Help);
    }
    if version {
        return Ok(CliAction::Version);
    }
    Ok(CliAction::Run { file })
}

pub fn usage() -> String {
    format!(
        "Usage: {BIN_NAME} [OPTIONS] [--] [FILE]\n\
         \n\
         Open and edit .mm mind maps.\n\
         \n\
         Arguments:\n\
         \x20 FILE                 Open an existing .mm file (otherwise a new map starts)\n\
         \n\
         Options:\n\
         \x20 -h, --help           Print help and exit\n\
         \x20 -V, --version        Print version and exit\n\
         \x20 --                   Treat the next argument as a file even if it starts with `-`\n\
         \n\
         Exit codes:\n\
         \x20 0  Success\n\
         \x20 1  File access, parse, or runtime error\n\
         \x20 2  Invalid command-line usage"
    )
}

pub fn version_string() -> String {
    format!("{BIN_NAME} {VERSION}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn no_args_runs_new_map() {
        assert_eq!(
            parse_args(args(&["mind-my-business"])).unwrap(),
            CliAction::Run { file: None }
        );
    }

    #[test]
    fn single_file_runs_open() {
        assert_eq!(
            parse_args(args(&["mind-my-business", "/tmp/a.mm"])).unwrap(),
            CliAction::Run {
                file: Some(PathBuf::from("/tmp/a.mm"))
            }
        );
    }

    #[test]
    fn help_and_version() {
        assert_eq!(parse_args(args(&["m", "--help"])).unwrap(), CliAction::Help);
        assert_eq!(parse_args(args(&["m", "-h"])).unwrap(), CliAction::Help);
        assert_eq!(
            parse_args(args(&["m", "--version"])).unwrap(),
            CliAction::Version
        );
        assert_eq!(parse_args(args(&["m", "-V"])).unwrap(), CliAction::Version);
    }

    #[test]
    fn unknown_option_and_multiple_files_are_usage_errors() {
        let err = parse_args(args(&["m", "--nope"])).unwrap_err();
        assert!(err.message.contains("unknown option"));
        let err = parse_args(args(&["m", "a.mm", "b.mm"])).unwrap_err();
        assert!(err.message.contains("at most one file"));
    }

    #[test]
    fn double_dash_ends_option_parsing() {
        assert_eq!(
            parse_args(args(&["m", "--", "-notes.mm"])).unwrap(),
            CliAction::Run {
                file: Some(PathBuf::from("-notes.mm"))
            }
        );
        assert_eq!(
            parse_args(args(&["m", "--", "--help"])).unwrap(),
            CliAction::Run {
                file: Some(PathBuf::from("--help"))
            }
        );
        assert_eq!(
            parse_args(args(&["m", "--"])).unwrap(),
            CliAction::Run { file: None }
        );
        let err = parse_args(args(&["m", "--", "a.mm", "b.mm"])).unwrap_err();
        assert!(err.message.contains("at most one file"));
    }

    #[test]
    fn help_text_mentions_usage_and_exit_codes() {
        let u = usage();
        assert!(u.contains("Usage: mind-my-business"));
        assert!(u.contains("Exit codes"));
        assert!(version_string().starts_with("mind-my-business "));
    }
}
