//! Whether a task can run now: `status`'s headline (REQ-CLI-010; external design §19.2, RFC 018).
//!
//! The decision is a pure function of what `status` has already found, so that its order is one
//! place and a test can hold it: the first of six reasons that holds is the answer.
//! `configuration_invalid`, `no_backend`, `backend_unavailable`, `model_not_listed`,
//! `daemon_differs`, `store_in_use`. `next` names only commands that exist.

use crate::app::{StoreState, StoreView};
use crate::config::ConfigPlace;
use crate::messages;
use std::path::Path;

/// Why a task cannot run now: a closed set, in the order it is decided (external design §19.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The configuration file does not load.
    ConfigurationInvalid,
    /// The default backend cannot decide: a fake backend without its script, or none named
    /// `default`.
    NoBackend,
    /// The default backend does not answer within LIM-M4.
    BackendUnavailable,
    /// It answers, and the configured model is not among those it lists.
    ModelNotListed,
    /// A daemon serves this data directory and would refuse this client's requests that change
    /// state: it runs another version, configuration or secret (handoff 018a-4).
    DaemonDiffers,
    /// Another embedded runtime holds the store.
    StoreInUse,
}

impl Reason {
    /// The word `--json` carries.
    pub fn word(self) -> &'static str {
        match self {
            Reason::ConfigurationInvalid => "configuration_invalid",
            Reason::NoBackend => "no_backend",
            Reason::BackendUnavailable => "backend_unavailable",
            Reason::ModelNotListed => "model_not_listed",
            Reason::DaemonDiffers => "daemon_differs",
            Reason::StoreInUse => "store_in_use",
        }
    }
}

/// The headline: whether a task can run now, and the one next step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Headline {
    /// Why not; `None` when a task can run.
    pub reason: Option<Reason>,
    /// The reason in words, for `ready: no (<why>)`.
    pub why: Option<String>,
    /// What to do next: one step, in a sentence.
    pub next: String,
}

impl Headline {
    /// A task can run now.
    pub fn ready(&self) -> bool {
        self.reason.is_none()
    }

    /// `ready: yes`, or `ready: no (<why>)`.
    pub fn ready_line(&self) -> String {
        match &self.why {
            None => "ready: yes".to_owned(),
            Some(why) => format!("ready: no ({why})"),
        }
    }

    /// `next: <one step>`.
    pub fn next_line(&self) -> String {
        format!("next: {}", self.next)
    }

    /// The two lines `status` opens with.
    pub fn lines(&self) -> [String; 2] {
        [self.ready_line(), self.next_line()]
    }

    /// The three additive fields of `status --json`: `ready`, `reason` (absent when ready), `next`.
    pub fn fields(&self) -> serde_json::Value {
        let mut value = serde_json::json!({ "ready": self.ready(), "next": self.next });
        if let Some(reason) = self.reason {
            value["reason"] = serde_json::json!(reason.word());
        }
        value
    }
}

/// What `status` found of the backend named `default`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefaultBackend<'a> {
    /// The configuration has no backend named `default`.
    Absent,
    /// It cannot be made or used as configured (a script that cannot be read, a `schema` mode its
    /// server refuses): the reason, as `status` says it.
    Unusable(&'a str),
    /// A fake backend without its script: nothing to decide with, and no address to reach.
    NoScript,
    /// It was probed (an engine, or a fake backend with its script, which has no address).
    Probed {
        /// The address it was asked at, for an engine.
        url: Option<&'a str>,
        /// The model configured.
        model: Option<&'a str>,
        /// It answered within LIM-M4.
        reachable: bool,
        /// The configured model is among those listed, when the listing was readable.
        model_listed: Option<bool>,
        /// The models it listed.
        listed: &'a [String],
    },
}

/// How a daemon that serves this data directory differs from this client: what its hello refuses
/// (handoff 018a-4). The client finds it as `daemon status` finds "your configuration file
/// differs", and as the hello finds a version: no request of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Difference {
    /// The daemon runs another version: it refuses every request but `stop`.
    Version {
        /// The daemon's version.
        daemon: String,
        /// This client's version.
        this: String,
    },
    /// The configuration file hashes differently: what changes state is refused.
    Configuration,
    /// A secret's value differs: what changes state is refused. The reference, never the value.
    Secret {
        /// The reference the daemon names.
        reference: Option<String>,
    },
}

/// A daemon that serves this data directory and would refuse this client's requests that change
/// state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DaemonDiffers {
    /// The daemon's process, when the system gave it.
    pub pid: Option<u32>,
    /// How it differs.
    pub difference: Difference,
}

/// What the decision reads.
pub struct Inputs<'a> {
    /// Where the configuration is.
    pub place: &'a ConfigPlace,
    /// The backend named `default`.
    pub default: DefaultBackend<'a>,
    /// The store as a reader finds it.
    pub store: &'a StoreView,
    /// A daemon serves this data directory and would refuse this client's requests that change
    /// state (its version, configuration or secret differs): the sixth reason, decided before the
    /// store, which that daemon holds.
    pub daemon_differs: Option<&'a DaemonDiffers>,
    /// A daemon serves this command: the daemon holds the store, which is how it is meant to be
    /// held, so the store is never the reason (external design §19.2: in served mode the daemon's
    /// view is the headline's).
    pub served: bool,
}

/// The sentence that says where the configuration is, for a next step.
fn where_to_write(place: &ConfigPlace) -> String {
    match place {
        ConfigPlace::File(path) => messages::path_text(path),
        ConfigPlace::NoFile(Some(path)) => {
            format!("{}, which does not exist yet", messages::path_text(path))
        }
        ConfigPlace::NoFile(None) => "your configuration file".to_owned(),
    }
}

/// The step that makes a model available, for `no_backend` (external design §19.6, "What names
/// them"): `mimlys init` when no configuration file exists, and the configuration's path
/// otherwise, because `init` never edits a file, so a file that exists is the person's to edit.
fn configure_a_model(place: &ConfigPlace) -> String {
    match place {
        ConfigPlace::NoFile(Some(_)) => {
            "run `mimlys init`: it writes a configuration for your model".to_owned()
        }
        ConfigPlace::NoFile(None) => {
            "run `mimlys init --config FILE`: it writes a configuration for your model (this user has no configuration directory, so say where)".to_owned()
        }
        ConfigPlace::File(_) => format!(
            "configure a model: put `[backends.default]` with `kind = \"openai_compatible\"`, `url` and `model` in {} (the book: Configuration, \"A local model\")",
            where_to_write(place)
        ),
    }
}

/// Whether a task can run now, and if not, the first reason in §19.2's order and its next step.
pub fn decide(inputs: &Inputs<'_>) -> Headline {
    // 1. `configuration_invalid` is decided before the file is read (`invalid_configuration`):
    // nothing below exists without a configuration.
    // 2. `no_backend`.
    match &inputs.default {
        DefaultBackend::Absent => {
            return Headline {
                reason: Some(Reason::NoBackend),
                why: Some("no backend named `default` is configured".to_owned()),
                next: configure_a_model(inputs.place),
            };
        }
        DefaultBackend::Unusable(reason) => {
            return Headline {
                reason: Some(Reason::NoBackend),
                why: Some(format!(
                    "the default backend cannot be used: {}",
                    messages::bounded(reason)
                )),
                next: format!(
                    "fix `[backends.default]` in {} as the backend line below says (`mimlys check` shows the file)",
                    where_to_write(inputs.place)
                ),
            };
        }
        DefaultBackend::NoScript => {
            return Headline {
                reason: Some(Reason::NoBackend),
                why: Some(
                    "no model is configured: the default backend is a fake one without a script"
                        .to_owned(),
                ),
                next: configure_a_model(inputs.place),
            };
        }
        DefaultBackend::Probed { .. } => {}
    }
    if let DefaultBackend::Probed {
        url,
        model,
        reachable,
        model_listed,
        listed,
    } = &inputs.default
    {
        // 3. `backend_unavailable`.
        if !reachable {
            let at = url
                .map(|u| format!(" at {}", messages::url_shown(u)))
                .unwrap_or_default();
            return Headline {
                reason: Some(Reason::BackendUnavailable),
                why: Some(format!("the engine{at} does not answer")),
                next: "start the engine, or correct `url` in [backends.default] (`mimlys check` shows the file)".to_owned(),
            };
        }
        // 4. `model_not_listed`.
        if *model_listed == Some(false) {
            let at = url
                .map(|u| format!(" at {}", messages::url_shown(u)))
                .unwrap_or_default();
            let wanted = model
                .map(|m| format!(" the model `{}`", messages::bounded(m)))
                .unwrap_or_else(|| " the configured model".to_owned());
            let names = if listed.is_empty() {
                "the engine lists no model: load one in it, then run `mimlys status` again"
                    .to_owned()
            } else {
                format!(
                    "set `model` in [backends.default] to one the engine lists: {}",
                    listed
                        .iter()
                        .map(|m| messages::bounded(m))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            return Headline {
                reason: Some(Reason::ModelNotListed),
                why: Some(format!("the engine{at} does not list{wanted}")),
                next: names,
            };
        }
    }
    // 5. `daemon_differs`: a daemon serves this data directory and would refuse what this client
    // changes. It comes before `store_in_use`, which a daemon of another version holds (it is not
    // a runtime of yours that will finish).
    if let Some(differs) = inputs.daemon_differs {
        return daemon_differs(differs);
    }
    // 6. `store_in_use`: another embedded runtime holds it. A daemon that serves this command is
    // the holder by design, and is not a reason.
    if !inputs.served && inputs.store.state == StoreState::InUse {
        let (who, wait) = match &inputs.store.holder {
            Some(holder) => (
                format!("runtime {}", holder.pid),
                format!("wait for runtime {} to finish", holder.pid),
            ),
            None => (
                "another runtime".to_owned(),
                "wait for the other runtime to finish".to_owned(),
            ),
        };
        return Headline {
            reason: Some(Reason::StoreInUse),
            why: Some(format!("{who} of yours holds the store")),
            next: format!(
                "{wait} (`mimlys status` shows what it runs), then run again; a task can be followed meanwhile with `mimlys events <task> --follow`"
            ),
        };
    }
    Headline {
        reason: None,
        why: None,
        next: "run a task: mimlys run \"<goal>\" --scope <dir>".to_owned(),
    }
}

/// The headline of a daemon that differs: why, and the one step.
fn daemon_differs(differs: &DaemonDiffers) -> Headline {
    let who = match differs.pid {
        Some(pid) => format!("the daemon (pid {pid}) that serves this data directory"),
        None => "the daemon that serves this data directory".to_owned(),
    };
    let how = match &differs.difference {
        Difference::Version { daemon, this } => {
            format!("runs mimlys {daemon}, and this is {this}")
        }
        Difference::Configuration => "runs another configuration than this file".to_owned(),
        Difference::Secret {
            reference: Some(reference),
        } => format!(
            "was started with another value of `{}` than the one now set",
            messages::bounded(reference)
        ),
        Difference::Secret { reference: None } => {
            "was started with another value of a secret than the one now set".to_owned()
        }
    };
    Headline {
        reason: Some(Reason::DaemonDiffers),
        why: Some(format!(
            "{who} {how}, and would refuse what changes state"
        )),
        next: "run `mimlys daemon restart`: the daemon then reads this version, configuration and secrets, and the tasks it paused are resumed".to_owned(),
    }
}

/// The headline of a configuration that does not load (decided before anything else): `path` is
/// the file that was read, when one was named or found.
pub fn invalid_configuration(path: Option<&Path>) -> Headline {
    let (where_, file) = match path {
        Some(path) => (
            format!("the configuration at {}", messages::path_text(path)),
            messages::path_text(path),
        ),
        None => (
            "the configuration".to_owned(),
            "the configuration file".to_owned(),
        ),
    };
    Headline {
        reason: Some(Reason::ConfigurationInvalid),
        why: Some(format!("{where_} does not load")),
        next: format!("correct {file} as the error says (`mimlys check` shows it again)"),
    }
}

#[cfg(test)]
mod tests;
