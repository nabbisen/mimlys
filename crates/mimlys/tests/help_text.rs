//! `--help` is true on every platform (REQ-CLI-010; RFC 018, handoff 018a item 5): what it says of
//! the daemon, of the configuration's default place, of `status` and of `--grant` is what 0.15
//! does on Linux, macOS and Windows.

mod common;
use common::run_bounded;

fn help(args: &[&str]) -> String {
    let mut cmd = common::mimlys();
    cmd.args(args).arg("--help");
    let dir = tempfile::tempdir().unwrap();
    let out = run_bounded(&mut cmd, dir.path());
    assert_eq!(out.code(), 0, "{args:?}: {}\n{}", out.stdout, out.stderr);
    out.stdout
}

/// The words of a help text with the line breaks the terminal width made taken out.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// REQ-CLI-010: the daemon is for every platform: a Unix socket on Linux and macOS, a named pipe
/// on Windows (since 0.14), and `--help` says so, never "Linux and macOS" alone.
#[test]
fn req_cli_010_the_daemons_help_names_the_pipe_of_windows() {
    for args in [&[][..], &["daemon"], &["daemon", "status"]] {
        let text = flat(&help(args));
        if args.is_empty() {
            assert!(
                text.contains("Unix socket (Linux and macOS) or a named pipe (Windows)"),
                "{text}"
            );
        }
        assert!(
            !text.contains("over a socket (Linux and macOS)"),
            "{args:?}: {text}"
        );
    }
    let text = flat(&help(&["daemon", "status"]));
    assert!(text.contains("named pipe on Windows"), "{text}");
}

/// REQ-CLI-010: the configuration's default place is named for each platform, `status` says that
/// it opens with whether a task can run, and the `--grant` examples are grants that are accepted
/// (`host_read` is reserved and refused, so it is no example).
#[test]
fn req_cli_010_the_help_of_the_main_commands_says_what_they_do() {
    let top = flat(&help(&[]));
    assert!(
        top.contains("`~/.config` on Linux")
            && top.contains("`~/Library/Application Support` on macOS")
            && top.contains("`%APPDATA%` on Windows"),
        "{top}"
    );
    let status = flat(&help(&["status"]));
    assert!(
        status.contains("whether a task can run now (`ready:` and `next:`)"),
        "{status}"
    );
    let run = flat(&help(&["run"]));
    assert!(!run.contains("host_read"), "{run}");
    for example in [
        "tool:write_file",
        "host_tool:cargo_test",
        "network:example.org:443",
    ] {
        assert!(run.contains(example), "{example}: {run}");
        assert!(
            mimlys::prompt::parse_grant(example).is_ok(),
            "{example} is not a grant mimlys accepts"
        );
    }
    assert!(mimlys::prompt::parse_grant("host_read:/path").is_err());
    let probe = flat(&help(&["model", "probe"]));
    assert!(
        probe.contains("a daemon that holds it runs it"),
        "the probe runs through a daemon: {probe}"
    );
}

/// Every command's help is there and exits 0.
#[test]
fn req_cli_010_every_commands_help_is_printed() {
    for args in [
        vec!["run"],
        vec!["task", "new"],
        vec!["task", "show"],
        vec!["task", "list"],
        vec!["task", "resume"],
        vec!["task", "pause"],
        vec!["task", "cancel"],
        vec!["task", "prune"],
        vec!["task", "output"],
        vec!["task", "delete"],
        vec!["approve"],
        vec!["reject"],
        vec!["answer"],
        vec!["grant"],
        vec!["revoke"],
        vec!["rollback"],
        vec!["promote"],
        vec!["events"],
        vec!["metrics"],
        vec!["status"],
        vec!["check"],
        vec!["runtime", "reap"],
        vec!["daemon", "start"],
        vec!["daemon", "stop"],
        vec!["daemon", "restart"],
        vec!["daemon", "status"],
        vec!["model", "probe"],
        vec!["interpreters", "list"],
        vec!["interpreters", "install"],
        vec!["toolchain", "list"],
        vec!["toolchain", "grant"],
        vec!["toolchain", "revoke"],
    ] {
        assert!(!help(&args).trim().is_empty(), "{args:?}");
    }
}
