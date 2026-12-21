//! A scratch world for the first-run suites (REQ-CLI-010): its own home for every directory the
//! platform names (`HOME`, `XDG_*`, `APPDATA`, `LOCALAPPDATA`), its own registry, and a
//! configuration file only when a test writes one. Where the platform asks the system for a
//! folder instead of the environment (Windows: the known folders), the scratch variables change
//! nothing and the suite meets the machine's own folders: the paths a test expects are then asked
//! of `directories` in the test's own process ([`World::default_config_path`]).

use serde_json::Value;
use std::net::TcpListener;
use std::path::{Path, PathBuf};

/// The scratch world.
pub struct World {
    /// The registry of the user's runtimes of this world.
    pub registry: super::Registry,
    /// Everything the world holds.
    pub dir: tempfile::TempDir,
}

impl World {
    /// A new, empty world.
    pub fn new() -> Self {
        Self {
            registry: super::Registry::new(),
            dir: tempfile::tempdir().unwrap(),
        }
    }

    /// The data directory a configuration of this world names.
    pub fn data(&self) -> PathBuf {
        self.dir.path().join("data")
    }

    /// The scratch home every platform variable names.
    pub fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    /// Where a command with no configuration file looks for one in this world, as the platform
    /// resolves it: the configuration directory's `mimlys/config.toml`.
    pub fn default_config_path(&self) -> PathBuf {
        if cfg!(windows) {
            // The system's known folder (`%APPDATA%` as resolved): the scratch variables do not
            // move it.
            directories::BaseDirs::new()
                .expect("a known folder")
                .config_dir()
                .join("mimlys")
                .join("config.toml")
        } else if cfg!(target_os = "macos") {
            self.home()
                .join("Library")
                .join("Application Support")
                .join("mimlys")
                .join("config.toml")
        } else {
            self.home().join("mimlys").join("config.toml")
        }
    }

    /// A version-2 file with `extra` after the data directory, at `config.toml` of the world.
    pub fn config(&self, extra: &str) -> PathBuf {
        let path = self.dir.path().join("config.toml");
        let data = self.data().to_string_lossy().replace('\\', "\\\\");
        std::fs::write(
            &path,
            format!(
                "config_version = 2\n[runtime]\ndata_dir = \"{data}\"\n{extra}{}",
                // The backend a task runs on is the one named `default` (a version-1 file had
                // it unwritten): one, the fake backend, unless the file names its own.
                if extra.contains("[backends") {
                    ""
                } else {
                    "[backends.default]\n"
                }
            ),
        )
        .unwrap();
        path
    }

    /// A configuration whose `default` backend is the fake one with an empty script.
    pub fn with_script(&self) -> PathBuf {
        let script = self.dir.path().join("script.json");
        std::fs::write(&script, "[]").unwrap();
        self.config(&format!(
            "[backends.default]\nkind = \"fake\"\nscript = {:?}\n",
            script.to_string_lossy()
        ))
    }

    /// A configuration whose `default` backend is an engine at `url`, model `model`.
    pub fn with_engine(&self, url: &str, model: &str) -> PathBuf {
        self.config(&format!(
            "[backends.default]\nkind = \"openai_compatible\"\nurl = {url:?}\nmodel = {model:?}\n"
        ))
    }

    /// The command, with `config` as `--config` or, for `None`, with no configuration named.
    pub fn command(&self, config: Option<&Path>, args: &[&str]) -> std::process::Command {
        let mut cmd = super::mimlys_in(&self.registry);
        let home = self.home();
        std::fs::create_dir_all(&home).unwrap();
        for key in [
            "HOME",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "XDG_STATE_HOME",
            "APPDATA",
            "LOCALAPPDATA",
        ] {
            cmd.env(key, &home);
        }
        cmd.env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"));
        match config {
            Some(config) => {
                cmd.arg("--config").arg(config);
                cmd.env("MIMLYS_CONFIG", "");
            }
            None => {
                cmd.env_remove("MIMLYS_CONFIG");
            }
        }
        cmd.args(args);
        cmd
    }

    /// Runs it bounded: the exit code, standard output and standard error.
    pub fn run(&self, config: Option<&Path>, args: &[&str]) -> (i32, String, String) {
        let out = super::run_bounded(&mut self.command(config, args), self.dir.path());
        (out.code(), out.stdout, out.stderr)
    }

    /// `--json`: the exit code and the document on standard output.
    pub fn json(&self, config: Option<&Path>, args: &[&str]) -> (i32, Value) {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (code, stdout, stderr) = self.run(config, &all);
        let value = serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}\n{stderr}"));
        (code, value)
    }

    /// A directory of the world to use as a task's scope.
    pub fn scope(&self) -> String {
        let scope = self.dir.path().join("scope");
        std::fs::create_dir_all(&scope).unwrap();
        scope.to_string_lossy().into_owned()
    }
}

/// A loopback address nothing listens on: bound, then released.
pub fn closed_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    format!("http://127.0.0.1:{port}/v1")
}
