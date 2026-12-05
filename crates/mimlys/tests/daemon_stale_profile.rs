//! The card of a task whose profile the configuration no longer has, with **a daemon that was not
//! restarted for the edited file** (handoff 018b-8, item 4; REQ-APR-007; external design §10.1,
//! §19.5). This is what `approval_card`'s test of the card cannot reach when the suite is served:
//! the served suite starts a daemon for each command it runs and stops it when the command ends
//! (`common::run_bounded` ends the daemons of its registry), so every command there meets a daemon
//! that read the file as it is. Here one daemon lives through the edit, as a person's does.
//!
//! The suite starts its own daemon (its name begins with `daemon_`), and every command goes
//! through `run_bounded`.

use serde_json::Value;
use std::path::PathBuf;

mod common;
use common::world::World;

const PROFILE: &str = "scribe";

struct Env {
    world: World,
    config: PathBuf,
    head: String,
}

impl Env {
    fn new() -> Self {
        let world = World::new();
        let script = world.dir.path().join("script.json");
        std::fs::write(
            &script,
            r#"[{"decision":"act","tool":"write_file","arguments":{"path":"notes/out.txt","content":"hello"}}]"#,
        )
        .unwrap();
        let config = world.dir.path().join("config.toml");
        let data = world.data().to_string_lossy().replace('\\', "\\\\");
        let head = format!(
            "config_version = 2\n[runtime]\ndata_dir = \"{data}\"\n[backends.default]\nkind = \"fake\"\nscript = {:?}\n",
            script.to_string_lossy()
        );
        let env = Self {
            world,
            config,
            head,
        };
        env.write_config(true);
        env
    }

    /// The configuration file, with the profile or without it: the same path, edited in place.
    fn write_config(&self, with_profile: bool) {
        let profile = format!(
            "[policy.profiles.{PROFILE}]\ntools = [\"write_file\"]\napproval_tools = [\"write_file\"]\n"
        );
        let text = if with_profile {
            format!("{}{profile}", self.head)
        } else {
            self.head.clone()
        };
        std::fs::write(&self.config, text).unwrap();
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        self.world.run(Some(&self.config), args)
    }

    fn json(&self, args: &[&str]) -> Value {
        let (code, value) = self.world.json(Some(&self.config), args);
        assert_eq!(code, 0, "{args:?}: {value}");
        value
    }

    /// A command that is refused: its error document.
    fn refused(&self, args: &[&str]) -> Value {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (code, stdout, stderr) = self.run(&all);
        assert_ne!(code, 0, "{args:?} was not refused: {stdout}\n{stderr}");
        serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("{args:?}: not JSON ({e}): {stdout}\n{stderr}"))
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let status = self.world.json(Some(&self.config), &["daemon", "status"]).1;
        let pid = status["daemon"]["pid"]
            .as_u64()
            .and_then(|p| u32::try_from(p).ok());
        let _ = self.run(&["daemon", "stop"]);
        if let Some(pid) = pid {
            std::thread::sleep(std::time::Duration::from_millis(300));
            common::kill_pid(pid);
        }
    }
}

/// REQ-APR-007: a daemon started with the profile, and the file edited without it while the daemon
/// runs. `task show` (a reader, with this client's file) says `[r]eject` with no claim; a rejection
/// is **refused by the daemon for the file that differs** (`unavailable`, `daemon`, naming `mimlys
/// daemon restart`), not for the profile, and the task stays at its card. After the restart the
/// daemon has the new file, and the refusal is the runtime's: `invalid_request`, naming the profile.
#[test]
fn req_apr_007_a_daemon_not_restarted_for_the_edited_file_refuses_the_file_and_then_the_profile() {
    let env = Env::new();
    let (code, stdout, stderr) = env.run(&["daemon", "start"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let scope = env.world.scope();
    let made = env.json(&["run", "write it", "--scope", &scope, "--profile", PROFILE]);
    assert_eq!(made["task"]["state"], "waiting_user", "{made}");
    let id = made["task"]["task_id"].as_str().unwrap().to_owned();
    let (_, before, _) = env.run(&["task", "show", &id]);
    assert!(
        before.contains("[r]eject (the model proposes again)"),
        "while the profile is there the card says what r does: {before}"
    );

    env.write_config(false);

    // The card is this client's reading of its own file: no claim.
    let (code, card, stderr) = env.run(&["task", "show", &id]);
    assert_eq!(code, 0, "{stderr}");
    assert!(
        card.contains("   [r]eject   [h]alt (reject and halt)   "),
        "{card}"
    );
    // The daemon was not restarted: it refuses what changes state, for the file, in its words.
    let error = env.refused(&["reject", &id]);
    assert_eq!(error["error"]["kind"], "unavailable", "{error}");
    assert_eq!(error["error"]["detail"]["component"], "daemon", "{error}");
    let message = error["error"]["message"].as_str().unwrap();
    assert!(message.contains("another configuration"), "{message}");
    assert!(message.contains("mimlys daemon restart"), "{message}");
    assert_eq!(
        env.json(&["task", "show", &id])["task"]["state"],
        "waiting_user"
    );

    // Restarted, it has the file: the runtime refuses, naming the profile, and the card is as it was.
    let (code, stdout, stderr) = env.run(&["daemon", "restart"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    for args in [&["reject", &id][..], &["reject", &id, "--halt"][..]] {
        let error = env.refused(args);
        assert_eq!(error["error"]["kind"], "invalid_request", "{error}");
        assert!(
            error["error"]["message"]
                .as_str()
                .unwrap()
                .contains("profile scribe is not in the policy"),
            "{error}"
        );
    }
    let view = env.json(&["task", "show", &id]);
    assert_eq!(view["task"]["state"], "waiting_user", "{view}");
    assert_eq!(view["pending_approval"]["status"], "pending", "{view}");
}
