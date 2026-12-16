//! Fail-closed environment configuration.
//!
//! Contract: the editor port is the `--port` argument when given, else
//! `$TACKLE_PORT`, else the `port` key of the XDG config file, else
//! 9770; it must be an unprivileged port. The state directory is
//! `$TACKLE_STATE_DIR`, else the file's `state_dir` key, else
//! `$XDG_STATE_HOME/tackle`, else `$HOME/.local/state/tackle`, and must
//! be absolute. Anything else is a startup error naming the variable
//! or argument.
//!
//! The config file is `$XDG_CONFIG_HOME/tackle/tackle.toml` (the
//! config home falls back to `$HOME/.config`); a missing file is not
//! an error — the compiled defaults apply. Precedence is always
//! argument/environment > config file > compiled default (Owner
//! ruling 2026-12-15).

use std::path::{Path, PathBuf};

/// Editor WebSocket port when neither `--port` nor `$TACKLE_PORT` is given.
pub const PORT_DEFAULT: u16 = 9770;
/// Lowest accepted port; privileged ports are refused.
pub const PORT_MIN: u16 = 1024;
pub const PORT_ENV: &str = "TACKLE_PORT";
/// Command-line argument that overrides `$TACKLE_PORT` when given.
pub const PORT_ARG: &str = "--port";
pub const STATE_DIR_ENV: &str = "TACKLE_STATE_DIR";
/// Source name used in errors for a value taken from the config file.
pub const FILE_SOURCE: &str = "tackle.toml";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("{variable}: {reason}")]
    Invalid {
        variable: &'static str,
        reason: String,
    },
    #[error("no state directory: set {STATE_DIR_ENV}, XDG_STATE_HOME or HOME")]
    NoStateDir,
}

/// A validated configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub port: u16,
    /// Absolute; holds the private capability directory.
    pub state_dir: PathBuf,
}

/// Raw environment values, passed in so tests need not mutate the process
/// environment.
#[derive(Debug, Default, Clone, Copy)]
pub struct Environment<'a> {
    /// Raw `--port` argument value; wins over `port` when non-empty.
    pub port_arg: Option<&'a str>,
    pub port: Option<&'a str>,
    /// `port` key of the config file, already parsed as an integer;
    /// loses to both the argument and the environment.
    pub file_port: Option<u16>,
    pub state_dir: Option<&'a str>,
    /// `state_dir` key of the config file; loses to `state_dir`.
    pub file_state_dir: Option<&'a str>,
    pub xdg_state_home: Option<&'a str>,
    pub home: Option<&'a str>,
}

pub fn resolve(environment: Environment<'_>) -> Result<Config, ConfigError> {
    let port = match environment.port_arg.filter(|value| !value.is_empty()) {
        Some(text) => parse_port(PORT_ARG, text)?,
        None => match environment.port.filter(|value| !value.is_empty()) {
            Some(text) => parse_port(PORT_ENV, text)?,
            None => match environment.file_port {
                Some(port) => {
                    if port < PORT_MIN {
                        return Err(ConfigError::Invalid {
                            variable: FILE_SOURCE,
                            reason: format!("port {port} is below {PORT_MIN}"),
                        });
                    }
                    port
                }
                None => PORT_DEFAULT,
            },
        },
    };
    let non_empty = |value: Option<&str>| value.filter(|text| !text.is_empty()).map(PathBuf::from);
    let state_dir = if let Some(explicit) = non_empty(environment.state_dir) {
        explicit
    } else if let Some(from_file) = non_empty(environment.file_state_dir) {
        from_file
    } else if let Some(xdg) = non_empty(environment.xdg_state_home) {
        xdg.join("tackle")
    } else if let Some(home) = non_empty(environment.home) {
        home.join(".local/state/tackle")
    } else {
        return Err(ConfigError::NoStateDir);
    };
    if !state_dir.is_absolute() {
        let variable = if non_empty(environment.state_dir).is_none()
            && non_empty(environment.file_state_dir).is_some()
        {
            FILE_SOURCE
        } else {
            STATE_DIR_ENV
        };
        return Err(ConfigError::Invalid {
            variable,
            reason: format!("`{}` is not an absolute path", state_dir.display()),
        });
    }
    Ok(Config { port, state_dir })
}

/// The config file's contents: every key optional, absence means
/// "fall through to the next precedence level".
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileConfig {
    pub port: Option<u16>,
    pub state_dir: Option<String>,
}

/// Resolve the config file path: `$XDG_CONFIG_HOME/tackle/tackle.toml`,
/// the config home falling back to `$HOME/.config` when the variable
/// is unset or empty. `None` when neither variable names a home.
pub fn config_file_path(xdg_config_home: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    let non_empty = |value: Option<&str>| value.filter(|text| !text.is_empty()).map(PathBuf::from);
    let base =
        non_empty(xdg_config_home).or_else(|| non_empty(home).map(|home| home.join(".config")))?;
    Some(base.join("tackle").join("tackle.toml"))
}

/// Parse config file text. Any malformed content is a startup error
/// naming the file: a file that exists but does not parse must never
/// be silently ignored.
pub fn parse_file(text: &str) -> Result<FileConfig, ConfigError> {
    toml::from_str(text).map_err(|error| ConfigError::Invalid {
        variable: FILE_SOURCE,
        reason: error.to_string(),
    })
}

/// Load the config file at `path`: a missing file yields the empty
/// config (compiled defaults apply); a present file must parse and
/// be readable, else a startup error naming the file.
pub fn load_file(path: &Path) -> Result<FileConfig, ConfigError> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse_file(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(FileConfig::default()),
        Err(error) => Err(ConfigError::Invalid {
            variable: FILE_SOURCE,
            reason: format!("{}: {error}", path.display()),
        }),
    }
}

/// Extract the `--port` value from the process arguments (program name
/// excluded). Accepts `--port <value>` and `--port=<value>`. Any other
/// argument, a repeated flag, or a missing value is a startup error
/// naming the offending argument: an argument is never silently
/// ignored. The returned value is raw; [`resolve`] validates it.
pub fn port_arg<'a>(args: &'a [String]) -> Result<Option<&'a str>, ConfigError> {
    let mut found: Option<&'a str> = None;
    let mut index = 0;
    while index < args.len() {
        let argument = args[index].as_str();
        let value = if argument == PORT_ARG {
            index += 1;
            match args.get(index) {
                Some(value) => value.as_str(),
                None => {
                    return Err(ConfigError::Invalid {
                        variable: PORT_ARG,
                        reason: "missing value".to_string(),
                    });
                }
            }
        } else if let Some(value) = argument.strip_prefix("--port=") {
            value
        } else {
            return Err(ConfigError::Invalid {
                variable: PORT_ARG,
                reason: format!("unrecognized argument `{argument}`"),
            });
        };
        if found.is_some() {
            return Err(ConfigError::Invalid {
                variable: PORT_ARG,
                reason: "given more than once".to_string(),
            });
        }
        found = Some(value);
        index += 1;
    }
    Ok(found)
}

fn parse_port(variable: &'static str, text: &str) -> Result<u16, ConfigError> {
    let invalid = |reason: String| ConfigError::Invalid { variable, reason };
    let port: u16 = text
        .parse()
        .map_err(|_| invalid(format!("`{text}` is not a port number")))?;
    if port < PORT_MIN {
        return Err(invalid(format!("{port} is below {PORT_MIN}")));
    }
    Ok(port)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Environment<'static> {
        Environment {
            home: Some("/h"),
            ..Environment::default()
        }
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn ok_port_defaults_to_9770() {
        assert_eq!(resolve(base()).expect("config").port, PORT_DEFAULT);
    }

    #[test]
    fn ok_file_port_beats_default_but_loses_to_env_and_arg() {
        let file_only = Environment {
            file_port: Some(19873),
            ..base()
        };
        assert_eq!(resolve(file_only).expect("file").port, 19873);
        let env_too = Environment {
            file_port: Some(19873),
            port: Some("19871"),
            ..base()
        };
        assert_eq!(resolve(env_too).expect("env").port, 19871);
        let arg_too = Environment {
            file_port: Some(19873),
            port: Some("19871"),
            port_arg: Some("19872"),
            ..base()
        };
        assert_eq!(resolve(arg_too).expect("arg").port, 19872);
    }

    #[test]
    fn adv_file_port_below_minimum_names_the_file() {
        let error = resolve(Environment {
            file_port: Some(80),
            ..base()
        })
        .expect_err("privileged file port");
        assert!(matches!(
            error,
            ConfigError::Invalid {
                variable: FILE_SOURCE,
                ..
            }
        ));
    }

    #[test]
    fn ok_file_state_dir_loses_to_env_and_must_be_absolute() {
        let file_only = Environment {
            file_state_dir: Some("/srv/tackle-state"),
            ..base()
        };
        assert_eq!(
            resolve(file_only).expect("file").state_dir,
            PathBuf::from("/srv/tackle-state")
        );
        let env_too = Environment {
            file_state_dir: Some("/srv/tackle-state"),
            state_dir: Some("/srv/env-state"),
            ..base()
        };
        assert_eq!(
            resolve(env_too).expect("env").state_dir,
            PathBuf::from("/srv/env-state")
        );
        let relative = resolve(Environment {
            file_state_dir: Some("relative/state"),
            ..base()
        })
        .expect_err("relative file state dir");
        assert!(matches!(
            relative,
            ConfigError::Invalid {
                variable: FILE_SOURCE,
                ..
            }
        ));
    }

    #[test]
    fn ok_config_file_path_resolution() {
        assert_eq!(
            config_file_path(Some("/xdg"), Some("/h")),
            Some(PathBuf::from("/xdg/tackle/tackle.toml"))
        );
        assert_eq!(
            config_file_path(None, Some("/h")),
            Some(PathBuf::from("/h/.config/tackle/tackle.toml"))
        );
        assert_eq!(
            config_file_path(Some(""), Some("/h")),
            Some(PathBuf::from("/h/.config/tackle/tackle.toml"))
        );
        assert_eq!(config_file_path(None, None), None);
    }

    #[test]
    fn ok_parse_file_round_trip_and_refusals() {
        let parsed =
            parse_file("port = 19873\nstate_dir = \"/srv/tackle-state\"\n").expect("parse");
        assert_eq!(parsed.port, Some(19873));
        assert_eq!(parsed.state_dir.as_deref(), Some("/srv/tackle-state"));
        assert_eq!(parse_file("").expect("empty"), FileConfig::default());
        assert!(parse_file("port = \"banana\"\n").is_err());
        assert!(parse_file("bogus_key = 1\n").is_err());
    }

    #[test]
    fn ok_port_arg_beats_env_beats_default() {
        let env_only = Environment {
            port: Some("19871"),
            ..base()
        };
        assert_eq!(resolve(env_only).expect("env").port, 19871);
        let both = Environment {
            port: Some("19871"),
            port_arg: Some("19872"),
            ..base()
        };
        assert_eq!(resolve(both).expect("both").port, 19872);
    }

    #[test]
    fn ok_empty_port_arg_counts_as_unset() {
        let environment = Environment {
            port: Some("19871"),
            port_arg: Some(""),
            ..base()
        };
        assert_eq!(resolve(environment).expect("config").port, 19871);
    }

    #[test]
    fn adv_bad_port_arg_names_the_argument_and_value() {
        for bad in ["banana", "80", "65536"] {
            let error = resolve(Environment {
                port_arg: Some(bad),
                ..base()
            })
            .expect_err(bad);
            assert!(
                matches!(
                    error,
                    ConfigError::Invalid {
                        variable: PORT_ARG,
                        ..
                    }
                ),
                "{error}"
            );
            assert!(error.to_string().contains(bad), "{error}");
        }
    }

    #[test]
    fn ok_port_arg_extraction_forms() {
        assert_eq!(port_arg(&args(&[])).expect("none"), None);
        assert_eq!(
            port_arg(&args(&["--port", "19871"])).expect("pair"),
            Some("19871")
        );
        assert_eq!(
            port_arg(&args(&["--port=19871"])).expect("equals"),
            Some("19871")
        );
    }

    #[test]
    fn adv_port_arg_extraction_refuses_bad_shapes() {
        for bad in [
            args(&["--port"]),
            args(&["--bogus"]),
            args(&["--port", "19871", "--port", "19872"]),
            args(&["19871"]),
        ] {
            assert!(port_arg(&bad).is_err(), "{bad:?}");
        }
    }
}
