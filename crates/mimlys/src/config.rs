//! Configuration (external design §19.1; REQ-CFG-001 … REQ-CFG-005).
//!
//! One TOML file with `config_version = 2` (1 is read through 0.14: its
//! `[backend]` is `backends.default`, REQ-CFG-007). Every section refuses unknown
//! keys; secrets are references (`env:NAME`, `file:PATH`); every default is
//! a value of the limits register; every range error states the range.

use mimlys_core::limits::{
    LIM_C1_CONTEXT_CHARS, LIM_H1_HOST_DEADLINE_MS, LIM_H1_HOST_DEADLINE_MS_RANGE,
    LIM_M1_REQUEST_MS, LIM_M2_MAX_TOKENS, LIM_O5_EXTERNAL_DEADLINE_MS,
    LIM_O5_EXTERNAL_DEADLINE_MS_RANGE, LIM_O6_SERVER_STARTUP_MS, LIM_O6_SERVER_STARTUP_MS_RANGE,
    LIM_O16_SERVER_SHUTDOWN_MS, LIM_O16_SERVER_SHUTDOWN_MS_RANGE,
    LIM_O16_SERVER_SHUTDOWN_WARN_BELOW_MS, LIM_S1_FUEL, LIM_S1_FUEL_RANGE, LIM_S2_DEADLINE_MS,
    LIM_S2_DEADLINE_MS_RANGE, LIM_S3_MEMORY_MIB, LIM_S3_MEMORY_MIB_RANGE, LIM_S4_OUTPUT_BYTES,
    LIM_S4_OUTPUT_BYTES_RANGE, LIM_W1_WORKSPACE_BYTES, LIM_W1_WORKSPACE_BYTES_RANGE,
    LIM_W2_WORKSPACE_FILES,
};
use mimlys_core::policy::{OnCancel, OnReject, Policy, Profile, Recovery};
use mimlys_core::spi::Locality;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod effort;
pub use effort::EffortSection;

/// The configuration schema version this binary writes and understands (REQ-CFG-007, from 0.13).
pub const CONFIG_VERSION: u32 = 2;
/// The oldest version still read: one `[backend]`, read as `backends.default`, through 0.14. The
/// release that prepares 1.0 removes it, before the freeze (RFC 015, Amendment 1).
pub const CONFIG_VERSION_OLDEST: u32 = 1;
/// The environment variable naming the configuration file.
pub const CONFIG_ENV: &str = "MIMLYS_CONFIG";
/// The file name under the platform configuration directory.
pub const CONFIG_FILE: &str = "config.toml";

/// A configuration error: the key path and what is wrong, with the
/// permitted values (CLR-3). Exit code 1.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("configuration{}: {reason}", key_text(.key))]
pub struct ConfigError {
    /// The key path, empty when the file as a whole is at fault.
    pub key: String,
    /// What is wrong and what is permitted.
    pub reason: String,
}

fn key_text(key: &str) -> String {
    if key.is_empty() {
        String::new()
    } else {
        format!(" key `{key}`")
    }
}

impl ConfigError {
    fn new(key: &str, reason: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            reason: reason.into(),
        }
    }
}

/// Parses `30s`, `15m`, `2h` or `1d` into milliseconds (a bare number is minutes): the text of
/// `--deadline` and of `[effort.<level>] deadline`.
pub(crate) fn parse_duration_ms(text: &str) -> Result<i64, String> {
    let text = text.trim();
    let (number, unit) = text.split_at(
        text.trim_end_matches(|c: char| c.is_ascii_alphabetic())
            .len(),
    );
    let not_a_duration = || format!("`{text}` is not a duration; use a number with s, m, h or d");
    let value: i64 = number.parse().map_err(|_| not_a_duration())?;
    let factor = match unit {
        "s" => 1000,
        "m" | "" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        _ => return Err(not_a_duration()),
    };
    value
        .checked_mul(factor)
        .ok_or_else(|| "duration too large".to_owned())
}

pub(crate) fn range<T: PartialOrd + std::fmt::Display>(
    key: &str,
    value: T,
    (min, max): (T, T),
) -> Result<(), ConfigError> {
    if value < min || value > max {
        return Err(ConfigError::new(
            key,
            format!("{value} is outside {min}..={max}"),
        ));
    }
    Ok(())
}

/// A secret given by reference (REQ-CFG-003). An inline value is refused
/// when the file is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecretRef {
    /// An environment variable.
    Env(String),
    /// A file whose content is the secret.
    File(PathBuf),
}

impl SecretRef {
    /// Parses `env:NAME` or `file:PATH`.
    pub fn parse(text: &str) -> Result<Self, String> {
        if let Some(name) = text.strip_prefix("env:") {
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Err("`env:` must be followed by a variable name".into());
            }
            return Ok(SecretRef::Env(name.to_owned()));
        }
        if let Some(path) = text.strip_prefix("file:") {
            if path.is_empty() {
                return Err("`file:` must be followed by a path".into());
            }
            return Ok(SecretRef::File(PathBuf::from(path)));
        }
        Err("secrets are given by reference as `env:NAME` or `file:PATH`, never inline".into())
    }

    /// The reference as written.
    pub fn reference(&self) -> String {
        match self {
            SecretRef::Env(name) => format!("env:{name}"),
            SecretRef::File(path) => format!("file:{}", path.display()),
        }
    }

    /// Reads the secret. Never logged, never printed. The error has no key: the caller, which
    /// knows where the reference was written, names it.
    pub fn resolve(&self) -> Result<String, ConfigError> {
        match self {
            SecretRef::Env(name) => std::env::var(name).map_err(|_| {
                ConfigError::new("", format!("environment variable {name} is not set"))
            }),
            SecretRef::File(path) => std::fs::read_to_string(path)
                .map(|s| s.trim_end().to_owned())
                .map_err(|e| {
                    ConfigError::new("", format!("cannot read the secret file: {}", e.kind()))
                }),
        }
    }
}

impl Serialize for SecretRef {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.reference())
    }
}

impl<'de> Deserialize<'de> for SecretRef {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        SecretRef::parse(&text).map_err(serde::de::Error::custom)
    }
}

/// The whole file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Must be [`CONFIG_VERSION`].
    pub config_version: u32,
    /// `[runtime]`.
    #[serde(default)]
    pub runtime: RuntimeSection,
    /// `[backends.<name>]` (REQ-CFG-007): one entry per backend, named by a short identifier
    /// ([`crate::backends::name_problem`]). A version-1 file's `[backend]` is the entry
    /// [`crate::backends::DEFAULT`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub backends: BTreeMap<String, BackendSection>,
    /// `[backend]` of a version-1 file, as parsed: [`Config::parse`] moves it into `backends`, so
    /// this is `None` in every configuration it returns.
    #[serde(default, skip_serializing)]
    backend: Option<BackendSection>,
    /// `[effort.<level>]` (REQ-TASK-013, REQ-CFG-007; from 0.13): the keys a level sets, by level
    /// name. A level that is absent here has the keys it ships with: `quick` its two
    /// (LIM-E4, LIM-E5), `standard` and `deep` none. A key in a section replaces the shipped one.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub effort: BTreeMap<String, EffortSection>,
    /// `[policy]`.
    #[serde(default)]
    pub policy: PolicySection,
    /// `[sandbox]` (validated now, used from M2).
    #[serde(default)]
    pub sandbox: SandboxSection,
    /// `[workspace]`.
    #[serde(default)]
    pub workspace: WorkspaceSection,
    /// `[logging]`.
    #[serde(default)]
    pub logging: LoggingSection,
    /// `[servers.<name>]` (RFC 009 §1).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub servers: BTreeMap<String, ServerSection>,
    /// `[host_tools.<name>]` (RFC 011 §6).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub host_tools: BTreeMap<String, HostToolSection>,
    /// `[interpreters.<language>]` (RFC 005 §6).
    #[serde(default)]
    pub interpreters: BTreeMap<String, InterpreterSection>,
}

/// Whether the TOML text has the top-level key `key`, however it is written (`[key]`, `key = {}`,
/// `[key.x]`), read from the parsed table and not from a typed section. A text that does not parse
/// has none here: the typed parse reports it.
fn has_table_key(text: &str, key: &str) -> bool {
    toml::from_str::<toml::Table>(text).is_ok_and(|table| table.contains_key(key))
}

impl Default for Config {
    fn default() -> Self {
        Self {
            config_version: CONFIG_VERSION,
            runtime: RuntimeSection::default(),
            // No file: the fake backend without a script, as before 0.13.
            backends: BTreeMap::from([(
                crate::backends::DEFAULT.to_owned(),
                BackendSection::default(),
            )]),
            backend: None,
            effort: BTreeMap::new(),
            policy: PolicySection::default(),
            sandbox: SandboxSection::default(),
            workspace: WorkspaceSection::default(),
            logging: LoggingSection::default(),
            servers: BTreeMap::new(),
            host_tools: BTreeMap::new(),
            interpreters: BTreeMap::new(),
        }
    }
}

/// `[interpreters.<language>]`: where the module is and which hash it must
/// `[host_tools.<name>]`: one declared host tool (RFC 011 §6; REQ-CONF-006).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostToolSection {
    /// The program: absolute, or a name resolved against the `bin` directories of `read_paths`.
    pub command: String,
    /// Fixed arguments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Literal arguments the model may add.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_args: Vec<String>,
    /// A regular expression any other added argument must match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arg_pattern: Option<String>,
    /// How many arguments the model may add.
    #[serde(default)]
    pub max_args: usize,
    /// `workspace_write`: the tool writes only inside the workspace, reversible
    /// through the snapshots; `external_read` exactly when `network = true`
    /// (the dependency step).
    pub effect: HostToolEffect,
    /// The deadline (LIM-H1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<i64>,
    /// Toolchain and cache directories the tool may read (`~` expanded).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_paths: Vec<String>,
    /// Fixed environment variables.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Variables copied from mimlys's environment.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_allow: Vec<String>,
    /// `true` makes this the dependency step: network allowed; the effect must
    /// be declared `external_read` (REQ-CONF-007, REQ-CONF-006).
    #[serde(default)]
    pub network: bool,
    /// `true` admits arguments that name a path outside the workspace (a `..`
    /// component, or a start with `/`, `\\`, `~` or a drive), which no argument
    /// may otherwise, whatever `arg_pattern` admits (A-34; external design
    /// §13.3). `check` and `status` show it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_paths: bool,
}

/// The effect a host tool may declare. Host tools write only inside the
/// workspace in this release: the worker's write set holds nothing else,
/// so a `host_write` declaration would promise what the confinement
/// refuses; it needs declared write paths first (RFC 011, deferred).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostToolEffect {
    /// Writes only inside the workspace (reversible through the snapshots).
    WorkspaceWrite,
    /// Reads from outside the host: the dependency step, the one tool with
    /// `network = true` (and only that tool).
    ExternalRead,
}

/// Why `host_read` and `host_write` grants, and the ceiling roots that would
/// bound them, are refused in this release (external design §9.1): no tool
/// reads or writes a host path through them yet, so a grant would change
/// nothing, and a root in the ceiling would promise what nothing uses.
pub const HOST_PATH_GRANTS_RESERVED: &str = "reserved: no tool reads or writes host paths through host_read or host_write grants in this release (host tools read their declared read_paths; promotion writes the project scope); remove it";

/// `~` and `~/…` expanded to the home directory; other paths unchanged.
pub fn expand_home(path: &str) -> String {
    let home = directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf());
    match (path.strip_prefix("~/"), path == "~", home) {
        (Some(rest), _, Some(h)) => h.join(rest).to_string_lossy().into_owned(),
        (None, true, Some(h)) => h.to_string_lossy().into_owned(),
        _ => path.to_owned(),
    }
}

impl Config {
    /// The host tools in force as the worker and the policy take them:
    /// `~` expanded, `env_allow` resolved from this process's environment
    /// into `env`, the deadline defaulted (RFC 011 §6).
    pub fn host_tools(&self) -> Vec<mimlys_core::host_tool::HostToolDeclaration> {
        self.host_tools
            .iter()
            .map(|(name, s)| {
                let mut env: BTreeMap<String, String> = s
                    .env
                    .iter()
                    .map(|(k, v)| (k.clone(), expand_home(v)))
                    .collect();
                for var in &s.env_allow {
                    if let Ok(v) = std::env::var(var) {
                        env.entry(var.clone()).or_insert(v);
                    }
                }
                mimlys_core::host_tool::HostToolDeclaration {
                    name: name.clone(),
                    command: expand_home(&s.command),
                    args: s.args.clone(),
                    allowed_args: s.allowed_args.clone(),
                    arg_pattern: s.arg_pattern.clone(),
                    max_args: s.max_args,
                    effect: match s.effect {
                        HostToolEffect::WorkspaceWrite => {
                            mimlys_core::action::EffectKind::WorkspaceWrite
                        }
                        HostToolEffect::ExternalRead => {
                            mimlys_core::action::EffectKind::ExternalRead
                        }
                    },
                    reversible: true,
                    timeout_ms: s.timeout_ms.unwrap_or(LIM_H1_HOST_DEADLINE_MS),
                    read_paths: s.read_paths.iter().map(|p| expand_home(p)).collect(),
                    env,
                    env_allow: s.env_allow.clone(),
                    network: s.network,
                    allow_paths: s.allow_paths,
                }
            })
            .collect()
    }
}

/// `[servers.<name>]`: one MCP server as a child process (RFC 009 §1).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerSection {
    /// The program.
    pub command: String,
    /// Its arguments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Environment variables copied from mimlys's environment; nothing else is inherited.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_allow: Vec<String>,
    /// Secrets placed in the child's environment, by reference.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env_secrets: BTreeMap<String, SecretRef>,
    /// Startup deadline (LIM-O6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub startup_ms: Option<i64>,
    /// The grace after its standard input closes, before its group is killed (LIM-O16).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shutdown_ms: Option<i64>,
    /// The server's declared maximum call time; no tool deadline falls below it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_call_ms: Option<i64>,
    /// The declared tools, by the server's tool name (REQ-MCP-004).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tools: BTreeMap<String, ToolDeclarationSection>,
}

/// `[servers.<name>.tools.<tool>]`: the administrator's effect declaration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolDeclarationSection {
    /// `external_read` or `external_write`.
    pub effect: ExternalEffect,
    /// Whether a repeat has the same result.
    #[serde(default)]
    pub idempotent: bool,
    /// Parameters holding destination URLs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub destination_arguments: Vec<String>,
    /// Deadline (LIM-O5 range).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<i64>,
}

/// The two effects an external tool may declare.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalEffect {
    /// Reads outside the host.
    ExternalRead,
    /// Writes outside the host.
    ExternalWrite,
}

impl Config {
    /// The servers in force, with secrets resolved from `secrets`
    /// (`servers.<name>.env.<VAR>`), as the MCP crate takes them.
    pub fn servers(
        &self,
        data_dir: &Path,
        secrets: &[(String, String)],
    ) -> Vec<mimlys_mcp::ServerConfig> {
        self.servers
            .iter()
            .map(|(name, s)| {
                let mut config =
                    mimlys_mcp::ServerConfig::new(name, PathBuf::from(&s.command), s.args.clone());
                config.env_allow = s.env_allow.clone();
                config.env_secrets = s
                    .env_secrets
                    .keys()
                    .filter_map(|var| {
                        let key = format!("servers.{name}.env.{var}");
                        secrets
                            .iter()
                            .find(|(k, _)| *k == key)
                            .map(|(_, v)| (var.clone(), v.clone()))
                    })
                    .collect();
                config.current_dir = Some(data_dir.to_path_buf());
                config.startup_ms = s.startup_ms.unwrap_or(LIM_O6_SERVER_STARTUP_MS);
                config.shutdown_ms = s.shutdown_ms.unwrap_or(LIM_O16_SERVER_SHUTDOWN_MS);
                config.max_call_ms = s.max_call_ms;
                config.tools = s
                    .tools
                    .iter()
                    .map(|(tool, d)| {
                        (
                            tool.clone(),
                            mimlys_mcp::Declaration {
                                effect: match d.effect {
                                    ExternalEffect::ExternalRead => {
                                        mimlys_core::action::EffectKind::ExternalRead
                                    }
                                    ExternalEffect::ExternalWrite => {
                                        mimlys_core::action::EffectKind::ExternalWrite
                                    }
                                },
                                idempotent: d.idempotent,
                                destination_arguments: d.destination_arguments.clone(),
                                timeout_ms: d.timeout_ms.unwrap_or(LIM_O5_EXTERNAL_DEADLINE_MS),
                            },
                        )
                    })
                    .collect();
                config
            })
            .collect()
    }

    /// The external tools the declarations admit to the ceiling (RFC 009 §4),
    /// as `server.tool`, with the server that declares each.
    pub fn declared_external_tools(&self) -> Vec<(String, String)> {
        self.servers
            .iter()
            .flat_map(|(server, s)| {
                s.tools
                    .keys()
                    .map(move |tool| (format!("{server}.{tool}"), server.clone()))
            })
            .collect()
    }

    /// The policy in force: the overlays resolved, then every declared
    /// external tool admitted to the ceiling (RFC 009 §4).
    pub fn resolve_policy(&self) -> Result<Policy, ConfigError> {
        let admitted: Vec<String> = self
            .declared_external_tools()
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        let declared: Vec<String> = self.host_tools.keys().cloned().collect();
        let mut policy = self.policy.resolve_with(&admitted, &declared)?;
        for d in self.host_tools() {
            policy.host_tools.insert(d.name.clone(), d);
        }
        Ok(policy)
    }

    /// Servers whose configured `shutdown_ms` is below LIM-O16's warning
    /// bound (`check` warns), with the value.
    pub fn short_shutdown_servers(&self) -> Vec<(String, i64)> {
        self.servers
            .iter()
            .filter_map(|(name, s)| {
                s.shutdown_ms
                    .filter(|v| *v < LIM_O16_SERVER_SHUTDOWN_WARN_BELOW_MS)
                    .map(|v| (name.clone(), v))
            })
            .collect()
    }

    /// External tools named in `policy.ceiling.tools` without a declaration:
    /// they run under the restrictive defaults (`check` warns).
    pub fn undeclared_external_tools(&self) -> Vec<String> {
        let declared = self.declared_external_tools();
        self.policy
            .ceiling
            .tools
            .iter()
            .flatten()
            .filter(|t| t.contains('.') && !declared.iter().any(|(d, _)| d == *t))
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}

/// `[interpreters.<language>]`: where a language's module is and what hash it must
/// have. A pinned language needs neither key (the shipped build applies);
/// another language needs both.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterpreterSection {
    /// Module path; the data directory's `interpreters/<sha256>.wasm` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<PathBuf>,
    /// Expected SHA-256; the pinned hash when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// The script file name inside `/tmp`; `main.<language>` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script_name: Option<String>,
}

/// `[runtime]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeSection {
    /// The data directory; the platform default when absent (external design §14.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_dir: Option<PathBuf>,
    /// Executions of this user that may run at once across all runtimes (LIM-X5, RFC 013
    /// decision 5): an execution beyond it waits for a slot, and `status` says so.
    #[serde(default = "default_admission_slots")]
    pub admission_slots: usize,
    /// How long a daemon with nothing to do waits before it exits: a duration (`30m`; from one
    /// minute to a week), or `never` (LIM-O13, external design §19.5, from 0.14).
    #[serde(default)]
    pub daemon_idle: DaemonIdle,
    /// Whether a client that finds no daemon starts one: `manual` (the default: it runs embedded,
    /// as without a daemon) or `on_demand` (the first client starts one, detached, waits for it
    /// and sends its request through it). External design §19.5, from 0.14.
    #[serde(default)]
    pub serve: ServeMode,
}

/// `[runtime] serve` (external design §19.5, "On-demand start"): what a client does when it finds no
/// daemon for its data directory. An unknown word is an error of the configuration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServeMode {
    /// A daemon is started by `mimlys daemon start` and by nothing else; a client that finds none
    /// runs embedded.
    #[default]
    Manual,
    /// The first client that finds no daemon starts one, and goes through it.
    OnDemand,
}

/// `[runtime] daemon_idle` (LIM-O13): the idle time after which a daemon exits, or `never`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DaemonIdle {
    /// The daemon runs until it is stopped.
    Never,
    /// It exits after this many milliseconds with no client and no task running, queued or
    /// waiting for the user.
    After(u64),
}

impl Default for DaemonIdle {
    fn default() -> Self {
        DaemonIdle::After(mimlys_core::limits::LIM_O13_DAEMON_IDLE_MS)
    }
}

impl DaemonIdle {
    /// The idle time, or none for `never`.
    pub fn duration(self) -> Option<std::time::Duration> {
        match self {
            DaemonIdle::Never => None,
            DaemonIdle::After(ms) => Some(std::time::Duration::from_millis(ms)),
        }
    }

    /// The word the file writes it as.
    pub fn text(self) -> String {
        match self {
            DaemonIdle::Never => "never".to_owned(),
            DaemonIdle::After(ms) if ms % 60_000 == 0 => format!("{}m", ms / 60_000),
            DaemonIdle::After(ms) => format!("{}s", ms / 1000),
        }
    }
}

impl Serialize for DaemonIdle {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text())
    }
}

impl<'de> Deserialize<'de> for DaemonIdle {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.trim() == "never" {
            return Ok(DaemonIdle::Never);
        }
        let ms = parse_duration_ms(&text).map_err(serde::de::Error::custom)?;
        u64::try_from(ms)
            .map(DaemonIdle::After)
            .map_err(|_| serde::de::Error::custom("a duration is not negative"))
    }
}

fn default_admission_slots() -> usize {
    mimlys_core::limits::LIM_X5_ADMISSION_SLOTS
}

impl Default for RuntimeSection {
    fn default() -> Self {
        Self {
            data_dir: None,
            admission_slots: default_admission_slots(),
            daemon_idle: DaemonIdle::default(),
            serve: ServeMode::default(),
        }
    }
}

/// Which backend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendKind {
    /// The scripted backend (tests, replay, the M1 demonstration).
    #[default]
    Fake,
    /// An OpenAI-compatible HTTP endpoint (M4).
    OpenaiCompatible,
}

/// Structured-output mode (M4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StructuredOutput {
    /// Probe the endpoint.
    #[default]
    Auto,
    /// Send the JSON schema.
    Schema,
    /// Plain text with the strict parser.
    None,
}

/// How the model's decision is asked for and read (REQ-MDL-009; RFC 012).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionTransport {
    /// `tool_calls` when the engine accepts `tools`, else `envelope`; `status` says which and why.
    #[default]
    Auto,
    /// The model's native function calls; an engine that refuses `tools` is `backend_unavailable`.
    ToolCalls,
    /// The decision envelope written as text; no request carries `tools`.
    Envelope,
}

/// `[backends.<name>]` (`[backend]` of a version-1 file).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackendSection {
    /// Which backend.
    #[serde(default)]
    pub kind: BackendKind,
    /// Endpoint of an `openai_compatible` backend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Model name of an `openai_compatible` backend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Where the backend runs; `remote` needs `policy.remote_backend_allowed`.
    #[serde(default = "default_locality")]
    pub locality: Locality,
    /// The decision transport (0.9).
    #[serde(default)]
    pub decision_transport: DecisionTransport,
    /// Structured-output mode; the `envelope` transport only.
    #[serde(default)]
    pub structured_output: StructuredOutput,
    /// Deadline of one model request (LIM-M1).
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: i64,
    /// Model requests of this user that may be in flight at once to this endpoint, across all
    /// runtimes (LIM-O12, RFC 013 decision 7): a llama-server with several slots serves
    /// requests in parallel by design.
    #[serde(default = "default_max_in_flight")]
    pub max_in_flight: usize,
    /// Maximum completion tokens (LIM-M2).
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    /// Context budget per request in characters (LIM-C1); `metrics` shows
    /// characters per prompt token so it can be set from a model's window.
    #[serde(default = "default_context_chars")]
    pub context_chars: usize,
    /// Sampling temperature of an `openai_compatible` backend; 0 for the
    /// most repeatable decisions the engine allows.
    #[serde(default)]
    pub temperature: f64,
    /// Credential, by reference only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<SecretRef>,
    /// Script file of the `fake` backend; an empty script when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<PathBuf>,
}

fn default_locality() -> Locality {
    Locality::Local
}
fn default_timeout_ms() -> i64 {
    LIM_M1_REQUEST_MS
}
fn default_max_in_flight() -> usize {
    mimlys_core::limits::LIM_O12_MAX_IN_FLIGHT
}
fn default_max_tokens() -> u32 {
    LIM_M2_MAX_TOKENS
}
fn default_context_chars() -> usize {
    LIM_C1_CONTEXT_CHARS
}

impl Default for BackendSection {
    fn default() -> Self {
        Self {
            kind: BackendKind::Fake,
            url: None,
            model: None,
            locality: Locality::Local,
            decision_transport: DecisionTransport::Auto,
            structured_output: StructuredOutput::Auto,
            timeout_ms: LIM_M1_REQUEST_MS,
            max_in_flight: default_max_in_flight(),
            max_tokens: LIM_M2_MAX_TOKENS,
            context_chars: LIM_C1_CONTEXT_CHARS,
            temperature: 0.0,
            api_key: None,
            script: None,
        }
    }
}

/// `[policy]`: overlays on the shipped policy of external design §9.2.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicySection {
    /// Profile used when a task names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_profile: Option<String>,
    /// Whether a `remote` backend may be used.
    #[serde(default)]
    pub remote_backend_allowed: bool,
    /// Mandatory clauses whose best-effort enforcement is accepted, by letter (`["K"]`) (RFC 011 §5).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accept_best_effort: Vec<String>,
    /// `[policy.ceiling]`.
    #[serde(default)]
    pub ceiling: CeilingSection,
    /// `[policy.profiles.<name>]`.
    #[serde(default)]
    pub profiles: BTreeMap<String, ProfileSection>,
    /// `[policy.exclusions]`.
    #[serde(default)]
    pub exclusions: ExclusionsSection,
    /// `[policy.recovery]`.
    #[serde(default)]
    pub recovery: Recovery,
}

/// `[policy.ceiling]`: each key replaces the shipped value when present.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CeilingSection {
    /// Roots a `host_read` grant may name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_read_roots: Option<Vec<String>>,
    /// Roots a `host_write` grant may name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_write_roots: Option<Vec<String>>,
    /// Domains a `network` grant may name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_domains: Option<Vec<String>>,
    /// Tools a `tool` grant may name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    /// Host tools a `host_tool` grant may name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_tools: Option<Vec<String>>,
    /// Highest step budget any profile may set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_steps: Option<u32>,
    /// The CPU share of a host tool's tree, in percent of the machine's cores
    /// (LIM-H7; clause C's CPU part, REQ-CONF-013).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_share: Option<u32>,
    /// The highest effort level any profile may allow (REQ-TASK-013): `quick`, `standard` or
    /// `deep`; absent means `deep`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort_max: Option<String>,
}

/// `[policy.profiles.<name>]`: a shipped profile is overlaid; a new one
/// needs at least `tools`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileSection {
    /// Tools granted at creation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    /// Declared host tools granted at creation (`host_tool` grants; RFC 011 §6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_tools: Option<Vec<String>>,
    /// LIM-T1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<u32>,
    /// LIM-T2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consecutive_rejections: Option<u32>,
    /// LIM-T6.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consecutive_failures: Option<u32>,
    /// LIM-T4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identical_decisions: Option<u32>,
    /// LIM-T3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executions_per_action: Option<u32>,
    /// Tools that always need approval in this profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_tools: Option<Vec<String>>,
    /// On rejection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_reject: Option<OnReject>,
    /// On cancellation of a running write action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_cancel: Option<OnCancel>,
    /// Whether promotion is available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub promote: Option<bool>,
    /// Whether the task may communicate outside the host (a `remote` backend).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external: Option<bool>,
    /// The highest effort level this profile allows, at most the ceiling's (REQ-TASK-013):
    /// `quick`, `standard` or `deep`; absent means the ceiling's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort_max: Option<String>,
}

/// `[policy.exclusions]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExclusionsSection {
    /// LIM-W4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub materialize: Option<Vec<String>>,
    /// LIM-W5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secrets: Option<Vec<String>>,
}

impl PolicySection {
    /// The policy in force: the shipped policy with this section's overlays,
    /// validated (REQ-CFG-004).
    pub fn resolve(&self) -> Result<Policy, ConfigError> {
        self.resolve_with(&[], &[])
    }

    /// As [`Self::resolve`], with `admitted` external tools in the ceiling
    /// before the profiles are checked against it (RFC 009 §4).
    pub fn resolve_with(
        &self,
        admitted: &[String],
        declared_host_tools: &[String],
    ) -> Result<Policy, ConfigError> {
        let mut policy = Policy::shipped();
        // The policy's own schema version (REQ-CAP-010) is not the file's: it stays 1, so that the
        // policy hash of a task made before 0.13 is the hash of the same policy now.
        if let Some(p) = &self.default_profile {
            policy.default_profile = p.clone();
        }
        policy.remote_backend_allowed = self.remote_backend_allowed;
        for letter in &self.accept_best_effort {
            let clause = mimlys_core::confine::Clause::ALL
                .iter()
                .find(|c| c.letter().to_string().eq_ignore_ascii_case(letter))
                .copied()
                .ok_or_else(|| {
                    ConfigError::new(
                        "policy.accept_best_effort",
                        format!("`{letter}` is not a clause letter (F, N, E, K, P, M, C)"),
                    )
                })?;
            if !clause.mandatory() {
                return Err(ConfigError::new(
                    "policy.accept_best_effort",
                    format!(
                        "`{letter}` may be best-effort already; only mandatory clauses are accepted here"
                    ),
                ));
            }
            if !policy.accept_best_effort.contains(&clause) {
                policy.accept_best_effort.push(clause);
            }
        }
        let c = &self.ceiling;
        if let Some(v) = &c.host_read_roots {
            policy.ceiling.host_read_roots = v.clone();
        }
        if let Some(v) = &c.host_write_roots {
            policy.ceiling.host_write_roots = v.clone();
        }
        if let Some(v) = &c.network_domains {
            policy.ceiling.network_domains = v.clone();
        }
        if let Some(v) = &c.tools {
            policy.ceiling.tools = v.clone();
        }
        for name in admitted {
            if !policy.ceiling.tools.contains(name) {
                policy.ceiling.tools.push(name.clone());
            }
        }
        if let Some(v) = &c.host_tools {
            policy.ceiling.host_tools = v.clone();
        }
        // RFC 011 §6: a host tool declaration admits its name to the ceiling,
        // before the profiles' `host_tools` are checked against it.
        for name in declared_host_tools {
            if !policy.ceiling.host_tools.contains(name) {
                policy.ceiling.host_tools.push(name.clone());
            }
        }
        if let Some(v) = c.max_steps {
            policy.ceiling.max_steps = v;
        }
        if let Some(v) = c.cpu_share {
            policy.ceiling.cpu_share = v;
        }
        if let Some(v) = &c.effort_max {
            policy.ceiling.effort_max = Some(effort_max_level("policy.ceiling.effort_max", v)?);
        }
        if let Some(v) = &self.exclusions.materialize {
            policy.exclusions.materialize = v.clone();
        }
        if let Some(v) = &self.exclusions.secrets {
            policy.exclusions.secrets = v.clone();
        }
        policy.recovery = self.recovery;
        for (name, section) in &self.profiles {
            let mut profile = match policy.profiles.get(name) {
                Some(existing) => existing.clone(),
                None => Profile {
                    name: name.clone(),
                    tools: section.tools.clone().ok_or_else(|| {
                        ConfigError::new(
                            &format!("policy.profiles.{name}.tools"),
                            "a new profile must list its tools",
                        )
                    })?,
                    host_tools: vec![],
                    budgets: Default::default(),
                    approval_tools: vec![],
                    promote: false,
                    external: false,
                    on_reject: OnReject::Continue,
                    on_cancel: OnCancel::Rollback,
                    effort_max: None,
                },
            };
            if let Some(v) = &section.tools {
                profile.tools = v.clone();
            }
            if let Some(v) = &section.host_tools {
                profile.host_tools = v.clone();
            }
            if let Some(v) = section.steps {
                profile.budgets.steps = v;
            }
            if let Some(v) = section.consecutive_rejections {
                profile.budgets.consecutive_rejections = v;
            }
            if let Some(v) = section.consecutive_failures {
                profile.budgets.consecutive_failures = v;
            }
            if let Some(v) = section.identical_decisions {
                profile.budgets.identical_decisions = v;
            }
            if let Some(v) = section.executions_per_action {
                profile.budgets.executions_per_action = v;
            }
            if let Some(v) = &section.approval_tools {
                profile.approval_tools = v.clone();
            }
            if let Some(v) = section.on_reject {
                profile.on_reject = v;
            }
            if let Some(v) = section.on_cancel {
                profile.on_cancel = v;
            }
            if let Some(v) = section.promote {
                profile.promote = v;
            }
            if let Some(v) = section.external {
                profile.external = v;
            }
            if let Some(v) = &section.effort_max {
                profile.effort_max = Some(effort_max_level(
                    &format!("policy.profiles.{name}.effort_max"),
                    v,
                )?);
            }
            policy.profiles.insert(name.clone(), profile);
        }
        policy
            .validate()
            .map_err(|e| ConfigError::new(&format!("policy.{}", e.key), e.reason))?;
        Ok(policy)
    }
}

/// The level an `effort_max` names, or the refusal that names the key and the levels there are.
fn effort_max_level(
    key: &str,
    text: &str,
) -> Result<mimlys_core::effort::EffortLevel, ConfigError> {
    mimlys_core::effort::EffortLevel::parse(text)
        .ok_or_else(|| ConfigError::new(key, crate::messages::not_an_effort_level(text)))
}

/// `[sandbox]` (M2 uses it; M1 validates it).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SandboxSection {
    /// LIM-S1.
    #[serde(default = "default_fuel")]
    pub fuel: u64,
    /// LIM-S2.
    #[serde(default = "default_sandbox_deadline_ms")]
    pub deadline_ms: i64,
    /// LIM-S3.
    #[serde(default = "default_memory_mib")]
    pub memory_mib: u32,
    /// LIM-S4.
    #[serde(default = "default_output_bytes")]
    pub output_bytes: u64,
}

fn default_fuel() -> u64 {
    LIM_S1_FUEL
}
fn default_sandbox_deadline_ms() -> i64 {
    LIM_S2_DEADLINE_MS
}
fn default_memory_mib() -> u32 {
    LIM_S3_MEMORY_MIB
}
fn default_output_bytes() -> u64 {
    LIM_S4_OUTPUT_BYTES
}

impl Default for SandboxSection {
    fn default() -> Self {
        Self {
            fuel: LIM_S1_FUEL,
            deadline_ms: LIM_S2_DEADLINE_MS,
            memory_mib: LIM_S3_MEMORY_MIB,
            output_bytes: LIM_S4_OUTPUT_BYTES,
        }
    }
}

/// `[workspace]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceSection {
    /// LIM-W1.
    #[serde(default = "default_max_bytes")]
    pub max_bytes: u64,
    /// LIM-W2.
    #[serde(default = "default_max_files")]
    pub max_files: u64,
}

fn default_max_bytes() -> u64 {
    LIM_W1_WORKSPACE_BYTES
}
fn default_max_files() -> u64 {
    LIM_W2_WORKSPACE_FILES
}

impl Default for WorkspaceSection {
    fn default() -> Self {
        Self {
            max_bytes: LIM_W1_WORKSPACE_BYTES,
            max_files: LIM_W2_WORKSPACE_FILES,
        }
    }
}

/// `[logging]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoggingSection {
    /// `error`, `warn`, `info`, `debug` or `trace`.
    #[serde(default = "default_level")]
    pub level: String,
    /// Log each request's messages and the model's reply, whatever `level` is (REQ-PRIV-004): warns at start.
    #[serde(default)]
    pub debug_prompts: bool,
}

fn default_level() -> String {
    "info".into()
}

impl Default for LoggingSection {
    fn default() -> Self {
        Self {
            level: default_level(),
            debug_prompts: false,
        }
    }
}

/// Where the configuration came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    /// The configuration.
    pub config: Config,
    /// The file, or `None` for the built-in defaults.
    pub path: Option<PathBuf>,
    /// Every configured secret, resolved once, as `(name, value)`
    /// (REQ-CFG-003): each backend's key under `backends.<name>.api_key`. They feed
    /// the redactor (REQ-CTX-007) and never appear in a log.
    pub secrets: Vec<(String, String)>,
    /// What the file uses that a later release stops reading: `check` says each once.
    pub deprecations: Vec<Deprecation>,
}

impl Loaded {
    /// Where the configuration is: the file in use, or, when there is none, the path the platform
    /// would read one at (RFC 018: a command that finds no file names the path it looked at).
    pub fn place(&self) -> ConfigPlace {
        match &self.path {
            Some(path) => ConfigPlace::File(path.clone()),
            None => ConfigPlace::NoFile(Config::default_path()),
        }
    }
}

/// Where the configuration is, as a message says it (REQ-CLI-010).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigPlace {
    /// A file, named or found.
    File(PathBuf),
    /// No file: the built-in defaults, and the path that was looked at (`None` where the system
    /// names no configuration directory).
    NoFile(Option<PathBuf>),
}

/// Something the file uses that is read now and will not be (REQ-MAIN-001).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deprecation {
    /// `config_version = 1`: one `[backend]`, read as `backends.default`; read through 0.14
    /// (REQ-CFG-007).
    ConfigVersion1,
}

impl Config {
    /// The interpreters in force: every pinned language, with the file's
    /// overrides, plus the languages the file adds (REQ-SBX-001).
    pub fn interpreters(
        &self,
        data_dir: &Path,
    ) -> Result<Vec<mimlys_exec::interpreters::Configured>, ConfigError> {
        use mimlys_exec::interpreters::{Configured, PINNED, default_module_path};
        let mut out = Vec::new();
        for p in PINNED {
            let section = self
                .interpreters
                .get(p.language)
                .cloned()
                .unwrap_or_default();
            let sha256 = section
                .sha256
                .clone()
                .unwrap_or_else(|| p.sha256.to_owned());
            out.push(Configured {
                language: p.language.to_owned(),
                module: section
                    .module
                    .clone()
                    .unwrap_or_else(|| default_module_path(data_dir, &sha256)),
                sha256,
                script_name: section
                    .script_name
                    .clone()
                    .unwrap_or_else(|| p.script_name.to_owned()),
            });
        }
        for (language, section) in &self.interpreters {
            if PINNED.iter().any(|p| p.language == language) {
                continue;
            }
            let key = format!("interpreters.{language}");
            let module = section.module.clone().ok_or_else(|| {
                ConfigError::new(
                    &format!("{key}.module"),
                    "required for a language mimlys does not ship",
                )
            })?;
            let sha256 = section.sha256.clone().ok_or_else(|| {
                ConfigError::new(
                    &format!("{key}.sha256"),
                    "required for a language mimlys does not ship",
                )
            })?;
            if sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(ConfigError::new(
                    &format!("{key}.sha256"),
                    "must be 64 hexadecimal characters",
                ));
            }
            out.push(Configured {
                language: language.clone(),
                module,
                sha256: sha256.to_ascii_lowercase(),
                script_name: section
                    .script_name
                    .clone()
                    .unwrap_or_else(|| format!("main.{language}")),
            });
        }
        Ok(out)
    }

    /// The file to read: `--config`, then `MIMLYS_CONFIG`, then the
    /// platform's configuration directory when the file exists there.
    pub fn locate(explicit: Option<&Path>) -> Option<PathBuf> {
        if let Some(p) = explicit {
            return Some(p.to_path_buf());
        }
        if let Some(p) = std::env::var_os(CONFIG_ENV).filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(p));
        }
        Self::default_path().filter(|p| p.is_file())
    }

    /// Where the platform keeps the configuration when no file is named (RFC 018): `mimlys/config.toml`
    /// under the user's configuration directory, which is `%APPDATA%` on Windows as the system
    /// resolves it. Whether a file is there or not: it is the path a command that finds none says it
    /// looked at.
    pub fn default_path() -> Option<PathBuf> {
        directories::BaseDirs::new().map(|b| b.config_dir().join("mimlys").join(CONFIG_FILE))
    }

    /// Reads and validates the file at `path`, or the defaults when there
    /// is none (REQ-CFG-002).
    pub fn load(path: Option<&Path>) -> Result<Loaded, ConfigError> {
        let (config, deprecations) = match path {
            Some(p) => {
                let text = std::fs::read_to_string(p).map_err(|e| {
                    ConfigError::new("", format!("cannot read {}: {}", p.display(), e.kind()))
                })?;
                Self::parse_noting(&text)?
            }
            None => (Config::default(), Vec::new()),
        };
        config.validate()?;
        let secrets = config.resolve_secrets()?;
        Ok(Loaded {
            config,
            path: path.map(Path::to_path_buf),
            secrets,
            deprecations,
        })
    }

    /// Resolves every secret reference; a value too short to redact safely
    /// is refused (REQ-CTX-007, `MIN_SECRET_CHARS`).
    pub fn resolve_secrets(&self) -> Result<Vec<(String, String)>, ConfigError> {
        let mut out = Vec::new();
        for (name, b) in &self.backends {
            let Some(key) = &b.api_key else { continue };
            let secret = format!("backends.{name}.api_key");
            let value = key
                .resolve()
                .map_err(|e| ConfigError::new(&secret, e.reason))?;
            if value.chars().count() < mimlys_core::limits::MIN_SECRET_CHARS {
                return Err(ConfigError::new(
                    &secret,
                    format!(
                        "the resolved value is shorter than {} characters and could not be redacted safely",
                        mimlys_core::limits::MIN_SECRET_CHARS
                    ),
                ));
            }
            out.push((secret, value));
        }
        for (name, s) in &self.servers {
            for (var, reference) in &s.env_secrets {
                let key = format!("servers.{name}.env.{var}");
                let value = reference
                    .resolve()
                    .map_err(|e| ConfigError::new(&key, e.reason))?;
                if value.chars().count() < mimlys_core::limits::MIN_SECRET_CHARS {
                    return Err(ConfigError::new(
                        &key,
                        format!(
                            "the resolved value is shorter than {} characters and could not be redacted safely",
                            mimlys_core::limits::MIN_SECRET_CHARS
                        ),
                    ));
                }
                out.push((key, value));
            }
        }
        Ok(out)
    }

    /// Parses TOML; an unknown key or an inline secret is an error naming the key.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        Self::parse_noting(text).map(|(config, _)| config)
    }

    /// As [`Config::parse`], with what the file uses that a later release stops reading
    /// (REQ-CFG-007). A version-1 file's `[backend]` is returned as `backends.default` and the
    /// configuration says `config_version = 2`: what `check` prints is the version-2 form, which
    /// reads back as the same value. A form that belongs to the other version is refused, naming
    /// the version it needs; a version that is neither is refused, naming both.
    pub fn parse_noting(text: &str) -> Result<(Self, Vec<Deprecation>), ConfigError> {
        let mut config = toml::from_str::<Config>(text).map_err(|e| {
            let message = e.message().to_owned();
            if message.contains("retention_days") {
                ConfigError::new(
                    "workspace.retention_days",
                    "removed: nothing expires; delete a task with `mimlys task delete`",
                )
            } else {
                ConfigError::new("", message)
            }
        })?;
        let version_one_backend = config.backend.take();
        let mut deprecations = Vec::new();
        match config.config_version {
            CONFIG_VERSION => {
                if version_one_backend.is_some() {
                    return Err(ConfigError::new(
                        "backend",
                        format!(
                            "`[backend]` is the form of config_version {CONFIG_VERSION_OLDEST}; with config_version = {CONFIG_VERSION} write `[backends.default]` (or another name) instead"
                        ),
                    ));
                }
            }
            CONFIG_VERSION_OLDEST => {
                // The mix is the header, not the entries: an empty `[backends]` reads as no entry
                // in the typed section, and the file still says the form of the other version.
                // So it is read from the parsed table (`backends` is a key of the file).
                if !config.backends.is_empty() || has_table_key(text, "backends") {
                    return Err(ConfigError::new(
                        "backends",
                        format!(
                            "`[backends]` is the form of config_version {CONFIG_VERSION}; set config_version = {CONFIG_VERSION}, or write the one backend as `[backend]`"
                        ),
                    ));
                }
                // A version-1 file without `[backend]` had the default section (the fake backend).
                config.backends.insert(
                    crate::backends::DEFAULT.to_owned(),
                    version_one_backend.unwrap_or_default(),
                );
                config.config_version = CONFIG_VERSION;
                deprecations.push(Deprecation::ConfigVersion1);
            }
            other => {
                return Err(ConfigError::new(
                    "config_version",
                    format!(
                        "{other} is not supported; this version reads {CONFIG_VERSION}, and {CONFIG_VERSION_OLDEST} through 0.14"
                    ),
                ));
            }
        }
        Ok((config, deprecations))
    }

    /// Checks versions, ranges and cross-field rules (REQ-CFG-001, CLR-3).
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.config_version != CONFIG_VERSION {
            return Err(ConfigError::new(
                "config_version",
                format!(
                    "{} is not supported; this version reads {CONFIG_VERSION}, and {CONFIG_VERSION_OLDEST} through 0.14",
                    self.config_version
                ),
            ));
        }
        for (key, roots) in [
            ("host_read_roots", &self.policy.ceiling.host_read_roots),
            ("host_write_roots", &self.policy.ceiling.host_write_roots),
        ] {
            if roots.as_ref().is_some_and(|r| !r.is_empty()) {
                return Err(ConfigError::new(
                    &format!("policy.ceiling.{key}"),
                    HOST_PATH_GRANTS_RESERVED,
                ));
            }
        }
        range(
            "runtime.admission_slots",
            self.runtime.admission_slots,
            mimlys_core::limits::LIM_X5_ADMISSION_SLOTS_RANGE,
        )?;
        if let DaemonIdle::After(ms) = self.runtime.daemon_idle {
            range(
                "runtime.daemon_idle",
                ms,
                mimlys_core::limits::LIM_O13_DAEMON_IDLE_RANGE_MS,
            )
            .map_err(|e| {
                ConfigError::new(
                    "runtime.daemon_idle",
                    format!("{}; use a duration from 1m to 7d, or `never`", e.reason),
                )
            })?;
        }
        self.validate_backends()?;
        for (name, s) in &self.servers {
            if name.is_empty()
                || !name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
                || !name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            {
                return Err(ConfigError::new(
                    &format!("servers.{name}"),
                    "a server name is lowercase letters, digits and underscores, starting with a letter",
                ));
            }
            if s.command.trim().is_empty() {
                return Err(ConfigError::new(
                    &format!("servers.{name}.command"),
                    "required",
                ));
            }
            if let Some(v) = s.startup_ms {
                range(
                    &format!("servers.{name}.startup_ms"),
                    v,
                    LIM_O6_SERVER_STARTUP_MS_RANGE,
                )?;
            }
            if let Some(v) = s.shutdown_ms {
                range(
                    &format!("servers.{name}.shutdown_ms"),
                    v,
                    LIM_O16_SERVER_SHUTDOWN_MS_RANGE,
                )?;
            }
            if let Some(v) = s.max_call_ms {
                range(
                    &format!("servers.{name}.max_call_ms"),
                    v,
                    LIM_O5_EXTERNAL_DEADLINE_MS_RANGE,
                )?;
            }
            for (tool, d) in &s.tools {
                if let Some(v) = d.timeout_ms {
                    range(
                        &format!("servers.{name}.tools.{tool}.timeout_ms"),
                        v,
                        LIM_O5_EXTERNAL_DEADLINE_MS_RANGE,
                    )?;
                }
            }
        }
        for (name, s) in &self.host_tools {
            if let Some(v) = s.timeout_ms {
                range(
                    &format!("host_tools.{name}.timeout_ms"),
                    v,
                    LIM_H1_HOST_DEADLINE_MS_RANGE,
                )?;
            }
        }
        for d in self.host_tools() {
            d.check().map_err(|e| ConfigError::new(&e.key, e.reason))?;
        }
        // REQ-CONF-011: a read path that would expose credentials is refused
        // at load, as written, with the narrower path to declare.
        // A read path never covers the data directory either (REQ-CONF-006,
        // A-06): the tasks' trees and the store lie in it.
        let data_dir = self.data_dir().ok();
        for (name, s) in &self.host_tools {
            for written in &s.read_paths {
                if let Some(reason) =
                    crate::toolchain::read_path_refusal(written, data_dir.as_deref())
                {
                    return Err(ConfigError::new(
                        &format!("host_tools.{name}.read_paths"),
                        reason,
                    ));
                }
            }
        }
        // REQ-CONF-011, external design §13.5: a command whose canonical
        // target leaves the read paths is refused at load, on every platform,
        // naming the resolved path to declare.
        if let Ok(data_dir) = self.data_dir() {
            let fixed = crate::app::fixed_read_paths(&data_dir);
            for d in self.host_tools() {
                if let Some(reason) = crate::toolchain::command_refusal(&d, &fixed) {
                    return Err(ConfigError::new(
                        &format!("host_tools.{}.command", d.name),
                        reason,
                    ));
                }
            }
        }
        let policy = self.resolve_policy()?;
        self.validate_effort(&policy)?;
        let s = &self.sandbox;
        range("sandbox.fuel", s.fuel, LIM_S1_FUEL_RANGE)?;
        range(
            "sandbox.deadline_ms",
            s.deadline_ms,
            LIM_S2_DEADLINE_MS_RANGE,
        )?;
        range("sandbox.memory_mib", s.memory_mib, LIM_S3_MEMORY_MIB_RANGE)?;
        if s.output_bytes > LIM_S4_OUTPUT_BYTES_RANGE.1 {
            // The maximum was 64 MiB before 0.12: say what it is now, and that it was lowered,
            // since a configuration that loaded then stops loading now.
            return Err(ConfigError::new(
                "sandbox.output_bytes",
                format!(
                    "{} is outside {}..={} (64 KiB to 16 MiB; the maximum was 64 MiB before 0.12, because a stream's bytes are held several times over while an execution is recorded)",
                    s.output_bytes, LIM_S4_OUTPUT_BYTES_RANGE.0, LIM_S4_OUTPUT_BYTES_RANGE.1
                ),
            ));
        }
        range(
            "sandbox.output_bytes",
            s.output_bytes,
            LIM_S4_OUTPUT_BYTES_RANGE,
        )?;
        let w = &self.workspace;
        range(
            "workspace.max_bytes",
            w.max_bytes,
            LIM_W1_WORKSPACE_BYTES_RANGE,
        )?;
        if w.max_files == 0 {
            return Err(ConfigError::new(
                "workspace.max_files",
                "must be at least 1",
            ));
        }
        self.interpreters(Path::new("."))?;
        const LEVELS: [&str; 5] = ["error", "warn", "info", "debug", "trace"];
        if !LEVELS.contains(&self.logging.level.as_str()) {
            return Err(ConfigError::new(
                "logging.level",
                format!("`{}` is not one of {LEVELS:?}", self.logging.level),
            ));
        }
        Ok(())
    }

    /// The data directory: `runtime.data_dir` or the platform's user data
    /// directory plus `mimlys` (external design §14.1).
    pub fn data_dir(&self) -> Result<PathBuf, ConfigError> {
        if let Some(p) = &self.runtime.data_dir {
            return Ok(p.clone());
        }
        directories::BaseDirs::new()
            .map(|b| b.data_local_dir().join("mimlys"))
            .ok_or_else(|| {
                ConfigError::new(
                    "runtime.data_dir",
                    "no home directory; set runtime.data_dir",
                )
            })
    }

    /// Whether a configured `runtime.data_dir` lies inside the temporary
    /// directory (REQ-WS-001): a cleaner of temporary files can then delete
    /// tasks. Both paths are compared canonical, the data directory by its
    /// longest existing ancestor when it does not exist yet. The default
    /// location is never configured and never in question.
    pub fn data_dir_in_temp_dir(&self) -> bool {
        self.runtime.data_dir.as_deref().is_some_and(|dir| {
            canonical_lenient(dir).starts_with(canonical_lenient(&std::env::temp_dir()))
        })
    }

    /// The resolved configuration as TOML, secrets as references only.
    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }
}

/// The path made absolute and canonical; a path that does not exist yet is
/// canonical up to its longest existing ancestor, followed by the rest with
/// its `..` resolved by name (nothing that does not exist can be a link).
pub(crate) fn canonical_lenient(path: &Path) -> PathBuf {
    use std::path::Component;
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let components: Vec<Component<'_>> = absolute.components().collect();
    for existing in (1..=components.len()).rev() {
        let prefix: PathBuf = components[..existing].iter().collect();
        if let Ok(mut canonical) = prefix.canonicalize() {
            for component in &components[existing..] {
                match component {
                    Component::ParentDir => {
                        canonical.pop();
                    }
                    Component::CurDir => {}
                    other => canonical.push(other),
                }
            }
            return canonical;
        }
    }
    absolute
}

#[cfg(test)]
mod tests;
