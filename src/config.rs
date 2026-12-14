//! Fail-closed environment configuration.
//!
//! Contract: the editor port is the `--port` argument when given, else
//! `$TACKLE_PORT`, else 9770; it must be an unprivileged port. The state
//! directory is `$TACKLE_STATE_DIR`, else `$XDG_STATE_HOME/tackle`, else
//! `$HOME/.local/state/tackle`, and must be absolute. Anything else is
//! a startup error naming the variable or argument.

use std::path::PathBuf;

/// Editor WebSocket port when neither `--port` nor `$TACKLE_PORT` is given.
pub const PORT_DEFAULT: u16 = 9770;
/// Lowest accepted port; privileged ports are refused.
pub const PORT_MIN: u16 = 1024;
pub const PORT_ENV: &str = "TACKLE_PORT";
/// Command-line argument that overrides `$TACKLE_PORT` when given.
pub const PORT_ARG: &str = "--port";
pub const STATE_DIR_ENV: &str = "TACKLE_STATE_DIR";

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
    pub state_dir: Option<&'a str>,
    pub xdg_state_home: Option<&'a str>,
    pub home: Option<&'a str>,
}

pub fn resolve(environment: Environment<'_>) -> Result<Config, ConfigError> {
    let port = match environment.port_arg.filter(|value| !value.is_empty()) {
        Some(text) => parse_port(PORT_ARG, text)?,
        None => match environment.port.filter(|value| !value.is_empty()) {
            None => PORT_DEFAULT,
            Some(text) => parse_port(PORT_ENV, text)?,
        },
    };
    let non_empty = |value: Option<&str>| value.filter(|text| !text.is_empty()).map(PathBuf::from);
    let state_dir = if let Some(explicit) = non_empty(environment.state_dir) {
        explicit
    } else if let Some(xdg) = non_empty(environment.xdg_state_home) {
        xdg.join("tackle")
    } else if let Some(home) = non_empty(environment.home) {
        home.join(".local/state/tackle")
    } else {
        return Err(ConfigError::NoStateDir);
    };
    if !state_dir.is_absolute() {
        return Err(ConfigError::Invalid {
            variable: STATE_DIR_ENV,
            reason: format!("`{}` is not an absolute path", state_dir.display()),
        });
    }
    Ok(Config { port, state_dir })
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
