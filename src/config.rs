use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use serde::Deserialize;

use crate::{error::ConfigError, utils};

#[derive(Subcommand, Debug, Clone)]
pub enum CommandArgs {
    /// Restart a specified service from the config file (if daemon is running)
    Restart {
        /// Name of the service to restart
        service: String,
    },
    /// Start a specified service (or multiple via tag) from the config file (if daemon is running)
    Start {
        /// Whether or not the argument should be interpreted as a tag
        #[arg(short, long, default_value_t = false)]
        tag: bool,
        /// Name of the service or tag to start
        service_or_tag: String,
    },
    /// Stop a specified service from the config file (if daemon is running)
    Stop {
        /// Name of the service to stop
        service: String,
    },
    /// Prints status of running/exited services (if daemon is running)
    Status,
    /// Stops all running services (if daemon is running)
    Shutdown,
}

/// Run multiple services from a TOML file.
#[derive(Parser, Debug, Clone)]
#[command(version, about, long_about = None)]
pub struct Args {
    /// path to config file with services to run
    #[arg(short, long, default_value_t = String::from("./services.toml"))]
    pub path: String,
    /// path to folder to write log files to
    #[arg(short, long, default_value_t = String::from("./"))]
    pub logs: String,
    /// Disable the interactive TUI and print logs to stdout instead
    /// (the TUI is also disabled automatically when stdout is not a terminal)
    #[arg(long, default_value_t = false)]
    pub no_tui: bool,
    #[command(subcommand)]
    pub command: Option<CommandArgs>,
}

#[derive(Deserialize, Debug, Default, Clone)]
pub struct Config {
    /// Default wait time in milliseconds before starting next process
    pub wait: Option<u64>,
    #[serde(default)]
    pub services: Vec<Service>,
    pub hooks: Option<Hooks>,
    /// Environment variables to set for all services
    pub env: Option<HashMap<String, String>>,
    /// Global variables that can be used in commands
    pub vars: Option<HashMap<String, String>>,
    /// Path to another config to extend. Path is relative to this config's path.
    /// The extended (base) config is loaded first and this config is merged over
    /// it: hash maps (`env`, `vars`) are unioned with this config's keys winning,
    /// and services are merged by name (see `Config::merge_over` for details).
    pub extends: Option<String>,
    /// (Windows only) always kill using `TASKKILL`, defaults to false
    #[serde(default)]
    pub use_taskkill: Option<bool>,
    /// Disable environment `$VAR`/`${VAR}` interpolation inside of environment variables
    #[serde(default)]
    pub disable_env_interpolation: Option<bool>,
    /// Disable environment `{{variable}}`/`{{ variable }}` substitution inside of commands
    #[serde(default)]
    pub disable_var_substitution: Option<bool>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(untagged)]
pub enum Command {
    String(String),
    Array(Vec<String>),
}

impl Command {
    pub fn parse(&self) -> Option<Vec<String>> {
        match self {
            Command::String(str) => shlex::split(str),
            Command::Array(vec) => Some(vec.clone()),
        }
    }

    pub fn parse_with_subst(&self, vars: &HashMap<String, String>) -> Option<Vec<String>> {
        match self {
            Command::String(str) => shlex::split(&utils::substitute_global_vars(str, vars)),
            Command::Array(vec) => Some(
                vec.iter()
                    .map(|s| utils::substitute_global_vars(s, vars))
                    .collect(),
            ),
        }
    }
}

#[derive(Deserialize, Debug, Clone)]
pub struct Hooks {
    /// runs before services are started
    pub prepare: Option<Command>,
    /// runs after all services were killed
    pub cleanup: Option<Command>,
}

#[derive(Deserialize, Default, Debug, Clone, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum ServiceRestartPolicy {
    #[default]
    No,
    OnFailure,
    Always,
}

#[derive(Deserialize, Default, Debug, Clone, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum ServiceState {
    #[default]
    Enabled,
    Disabled,
    Masked,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Service {
    /// The name of the service shown in the CLI output, also used for the `depends` field
    pub name: String,
    /// A command parsed like in a POSIX shell (using `shlex`).
    /// Optional so that an extending config can override only parts of a
    /// service (e.g. just its `env`); validated to be present after loading.
    pub cmd: Option<Command>,
    /// The working directory of the invoked command, defaults to pwd of service runner
    pub pwd: Option<String>,
    /// A command whose exit code determines whether the service is started or not
    pub cond: Option<Command>,
    /// Additional environment variables to set for the invoked process
    pub env: Option<HashMap<String, String>>,
    /// Kill other processes when this process crashes
    pub required: Option<bool>,
    /// Restart process when it crashes (`required` needs to be false/unset)
    pub restart: Option<ServiceRestartPolicy>,
    /// Wait time in milliseconds before starting next process
    pub wait: Option<u64>,
    /// (Windows only) The new process has a new console, instead of inheriting its parent's console
    pub create_window: Option<bool>,
    /// If "disabled", skips starting this service (defaults to "enabled")
    /// If "masked", any attempt at starting this service will fail (e.g. manually starting it)
    pub state: Option<ServiceState>,
    /// List of tags that can be used to start multiple related services
    pub tags: Option<Vec<String>>,
    /// List of services that this service depends on
    pub depends: Option<Vec<String>>,
}

impl Config {
    /// Merge `base` into this config, where `self` is the extending (child)
    /// config and takes precedence. Hash maps (`env`, `vars`) are unioned with
    /// the child's keys overwriting the base's. Services are merged by `name`:
    /// a service defined in both keeps the base's position in the list, while
    /// services only in the child are appended at the end.
    pub fn merge_over(&mut self, base: Config) {
        if self.wait.is_none() {
            self.wait = base.wait;
        }
        match (&mut self.hooks, base.hooks) {
            (Some(child), Some(base)) => {
                if child.prepare.is_none() {
                    child.prepare = base.prepare;
                }
                if child.cleanup.is_none() {
                    child.cleanup = base.cleanup;
                }
            }
            (None, base_hooks) => self.hooks = base_hooks,
            _ => {}
        }
        merge_hashmap(&mut self.env, base.env);
        merge_hashmap(&mut self.vars, base.vars);
        self.services = merge_services(std::mem::take(&mut self.services), base.services);
        if self.use_taskkill.is_none() {
            self.use_taskkill = base.use_taskkill;
        }
        if self.disable_env_interpolation.is_none() {
            self.disable_env_interpolation = base.disable_env_interpolation;
        }
        if self.disable_var_substitution.is_none() {
            self.disable_var_substitution = base.disable_var_substitution;
        }
    }
}

impl Service {
    /// Merge `base` into this service, where `self` is the extending (child)
    /// service and takes precedence. Every field set on the child wins; `env`
    /// is unioned with the child's keys overwriting; `tags` and `depends` are
    /// unioned and deduplicated (base entries first, then child-only entries).
    pub fn merge_over(&mut self, base: Service) {
        let Service {
            name: _,
            cmd,
            pwd,
            cond,
            env,
            required,
            restart,
            wait,
            create_window,
            state,
            tags,
            depends,
        } = base;
        if self.cmd.is_none() {
            self.cmd = cmd;
        }
        if self.pwd.is_none() {
            self.pwd = pwd;
        }
        if self.cond.is_none() {
            self.cond = cond;
        }
        merge_hashmap(&mut self.env, env);
        if self.required.is_none() {
            self.required = required;
        }
        if self.restart.is_none() {
            self.restart = restart;
        }
        if self.wait.is_none() {
            self.wait = wait;
        }
        if self.create_window.is_none() {
            self.create_window = create_window;
        }
        if self.state.is_none() {
            self.state = state;
        }
        merge_string_list(&mut self.tags, tags);
        merge_string_list(&mut self.depends, depends);
    }
}

/// Union two optional hash maps: entries from `base` are inserted only when
/// the key is not already present in `child` (child wins on conflict).
fn merge_hashmap(
    child: &mut Option<HashMap<String, String>>,
    base: Option<HashMap<String, String>>,
) {
    match (&mut *child, base) {
        (Some(child), Some(base)) => {
            for (key, value) in base {
                child.entry(key).or_insert(value);
            }
        }
        (None, base) => *child = base,
        _ => {}
    }
}

/// Union two optional string lists, deduplicated: base entries come first,
/// then entries only present in the child are appended in order.
fn merge_string_list(child: &mut Option<Vec<String>>, base: Option<Vec<String>>) {
    match (&mut *child, base) {
        (Some(child), Some(base)) => {
            let mut merged = base;
            for item in child.drain(..) {
                if !merged.contains(&item) {
                    merged.push(item);
                }
            }
            *child = merged;
        }
        (None, base) => *child = base,
        _ => {}
    }
}

/// Merge two service lists by name. Services present in both keep the base's
/// position in the list (merged via `Service::merge_over` with the child
/// winning); services only in the child are appended at the end.
fn merge_services(child: Vec<Service>, base: Vec<Service>) -> Vec<Service> {
    let mut result = base;
    let mut index: HashMap<String, usize> = result
        .iter()
        .enumerate()
        .map(|(i, service)| (service.name.clone(), i))
        .collect();
    for child_service in child {
        match index.get(&child_service.name) {
            Some(&i) => {
                // the child service wins, but keeps the base's position
                let base_service = std::mem::replace(&mut result[i], child_service);
                result[i].merge_over(base_service);
            }
            None => {
                index.insert(child_service.name.clone(), result.len());
                result.push(child_service);
            }
        }
    }
    result
}

pub fn load_config(config_path: &str) -> Result<Config, ConfigError> {
    log::info!("Loading config from {}...", config_path);
    let mut visited = Vec::new();
    let config = load_config_recursive(Path::new(config_path), &mut visited)?;
    // `cmd` is optional while merging (an extending config may only override
    // parts of a service), but every service needs a command to be runnable
    for service in &config.services {
        if service.cmd.is_none() {
            return Err(ConfigError::MissingCommand(service.name.clone()));
        }
    }
    Ok(config)
}

fn load_config_recursive(
    config_path: &Path,
    visited: &mut Vec<PathBuf>,
) -> Result<Config, ConfigError> {
    let canonical = fs::canonicalize(config_path).unwrap_or_else(|_| config_path.to_path_buf());
    if visited.contains(&canonical) {
        return Err(ConfigError::CyclicExtends(
            config_path.to_string_lossy().into_owned(),
        ));
    }
    visited.push(canonical);

    let raw_toml = fs::read_to_string(config_path)?;
    let mut config: Config = toml::from_str(&raw_toml)?;
    if let Some(extends) = config.extends.take() {
        let parent_path = match config_path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir.join(&extends),
            _ => PathBuf::from(&extends),
        };
        log::info!(
            "Extending config from {}...",
            parent_path.to_string_lossy()
        );
        let base = load_config_recursive(&parent_path, visited)?;
        config.merge_over(base);
    }
    Ok(config)
}
