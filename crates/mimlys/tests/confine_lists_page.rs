//! The confinement's lists against external design §13.3 (handoff 021f, item 8; REQ-CONF-011,
//! REQ-CONF-005).
//!
//! §13.3 states what each backend lets a worker read, and the reasons its self-check gives. The
//! lists are in the code (`system_read_paths` of the runtime for Linux, `SYSTEM_READ` and the
//! constants of `confine/macos.rs`), and nothing held the page to them: a path could be added to the
//! profile, or taken out, and the page keep the old set. This test reads the page's paragraph of
//! each platform and requires, both ways:
//!
//! - each path of the code's list is in backticks in the paragraph;
//! - each absolute path in backticks in the paragraph is in the code's list.
//!
//! macOS's is read from the code the profile is generated from, on every platform
//! (`mimlys_exec::confine::macos` is compiled everywhere); Linux's from the text of
//! `crates/mimlys/src/app.rs`, whose lists are private.
//!
//! The macOS self-check's reasons (`report`) are held the same way: each reason the code gives is
//! named on the page, and each reason the page names is one the code gives.

use mimlys_core::confine::ClauseState;
use mimlys_exec::confine::macos::{
    self, CERT_FILE, COMMAND_LINE_TOOLS, MACH_SERVICES, MARKER_PREFIX, MDNSRESPONDER_SOCKET,
    Outcome, ROSETTA_RUNTIME, XCODE_SELECT_LINK,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// §13.3 of the external design, and `None` when the page is not in this source tree.
fn section() -> Option<String> {
    let text =
        std::fs::read_to_string(root().join("docs/src/maintainers/external-design.md")).ok()?;
    let start = text.find("\n### 13.3 ")?;
    let end = start + text[start + 1..].find("\n### 13.4 ")?;
    Some(text[start..end].to_owned())
}

/// The paragraph that starts with `marker`: the page writes one paragraph to a line.
fn paragraph(section: &str, marker: &str) -> String {
    let from = section
        .find(marker)
        .unwrap_or_else(|| panic!("§13.3 has no paragraph that starts {marker:?}"));
    let rest = &section[from..];
    let end = rest.find('\n').unwrap_or(rest.len());
    rest[..end].to_owned()
}

/// What is between pairs of backticks in the text.
fn backticked(text: &str) -> Vec<String> {
    text.split('`')
        .enumerate()
        .filter(|(i, _)| i % 2 == 1)
        .map(|(_, s)| s.to_owned())
        .collect()
}

fn absolute(items: Vec<String>) -> BTreeSet<String> {
    items.into_iter().filter(|s| s.starts_with('/')).collect()
}

fn as_strings(paths: &[PathBuf]) -> BTreeSet<String> {
    paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

/// The two sets are one: what the code names and the page names.
fn hold(platform: &str, code: &BTreeSet<String>, page: &BTreeSet<String>) {
    let unnamed: Vec<_> = code.difference(page).collect();
    let unknown: Vec<_> = page.difference(code).collect();
    assert!(
        unnamed.is_empty() && unknown.is_empty(),
        "{platform}: §13.3 does not name {unnamed:?}; it names {unknown:?}, which the code does not have"
    );
}

/// REQ-CONF-011 (external design §13.3): the macOS read set the page states is the profile's.
#[test]
fn req_conf_011_the_macos_read_set_of_the_page_is_the_profiles() {
    let Some(section) = section() else {
        eprintln!("skipped: the external design is not in this source tree");
        return;
    };
    let text = paragraph(&section, "The macOS read set (REQ-CONF-011) is:");
    // A Mac with an Xcode selected, Rosetta installed, and a per-user temporary directory.
    let developer = PathBuf::from("/Applications/Xcode.app/Contents/Developer");
    let with_xcode = macos::system_read_paths_from(
        Some(developer.clone()),
        false,
        true,
        Some(PathBuf::from("/var/folders/ab/cd/T/")),
    );
    // A Mac with only the Command Line Tools.
    let with_tools = macos::system_read_paths_from(None, true, false, None);
    let mut code = as_strings(&with_xcode);
    code.extend(as_strings(&with_tools));
    // Machine-specific: the Xcode's directory and the user's temporary directory are named as what
    // they are (`Contents/SharedFrameworks`, the cache), not as a path.
    code.retain(|p| !p.starts_with("/Applications/") && !p.starts_with("/var/folders/"));
    code.insert(XCODE_SELECT_LINK.to_owned());
    let page = absolute(backticked(&text));
    hold("macOS read set", &code, &page);
    // What the machine-specific entries are, in words.
    let named = backticked(&text);
    assert!(
        named.iter().any(|n| n == "Contents/SharedFrameworks")
            && with_xcode
                .iter()
                .any(|p| p.ends_with("Contents/SharedFrameworks")),
        "the Xcode's `Contents/SharedFrameworks` is named, and is what the code adds"
    );
    assert!(
        text.contains("`xcrun` cache"),
        "the `xcrun` cache is named, and the code adds one"
    );
    assert!(
        with_xcode.iter().any(|p| p.ends_with("xcrun_db")),
        "the code adds the cache file"
    );
    assert!(
        with_tools
            .iter()
            .any(|p| p == Path::new(COMMAND_LINE_TOOLS))
            && with_xcode.iter().any(|p| p == Path::new(ROSETTA_RUNTIME)),
        "the code's fallbacks are the ones the page names"
    );
}

/// REQ-CONF-011 (§13.3): the rest of the macOS profile's literals are on the page: the mach services,
/// the marker, the name-lookup socket and the certificate file.
#[test]
fn req_conf_011_the_macos_profiles_other_literals_are_on_the_page() {
    let Some(section) = section() else {
        eprintln!("skipped: the external design is not in this source tree");
        return;
    };
    let named = backticked(&section);
    for service in MACH_SERVICES {
        assert!(
            named.iter().any(|n| n == service),
            "§13.3 does not name the mach service {service}"
        );
    }
    assert!(
        named.iter().any(|n| n.starts_with(MARKER_PREFIX)),
        "§13.3 does not name the marker's prefix {MARKER_PREFIX}"
    );
    assert!(
        named.iter().any(|n| n == CERT_FILE),
        "§13.3 does not name the certificate file {CERT_FILE}"
    );
    let socket = Path::new(MDNSRESPONDER_SOCKET)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap();
    assert!(
        named.iter().any(|n| n == socket),
        "§13.3 does not name the name-lookup socket {socket}"
    );
}

/// REQ-CONF-005 (§13.3): the reasons of the macOS self-check the page names are the code's.
#[test]
fn req_conf_005_the_macos_self_check_reasons_of_the_page_are_the_codes() {
    let Some(section) = section() else {
        eprintln!("skipped: the external design is not in this source tree");
        return;
    };
    let text = paragraph(&section, "The worker applies the profile, then checks it:");
    let outcomes = [
        Outcome::Missing,
        Outcome::BadProfile("x".to_owned()),
        Outcome::Rejected("x".to_owned()),
        Outcome::Applied {
            filesystem: Some("x".to_owned()),
            network: Some("x".to_owned()),
            membership: Some("x".to_owned()),
        },
    ];
    let mut code = BTreeSet::new();
    for outcome in &outcomes {
        for state in macos::report(true, outcome).values() {
            if let ClauseState::Unavailable { reason } = state {
                code.insert(reason.split(':').next().unwrap_or(reason).to_owned());
            }
        }
    }
    let page: BTreeSet<String> = backticked(&text)
        .into_iter()
        .filter(|s| s.starts_with("seatbelt_") || s.starts_with("membership_"))
        .collect();
    assert!(code.len() >= 5, "the reasons were not read: {code:?}");
    let unnamed: Vec<_> = code.difference(&page).collect();
    let unknown: Vec<_> = page.difference(&code).collect();
    assert!(
        unnamed.is_empty() && unknown.is_empty(),
        "macOS self-check: §13.3 does not name {unnamed:?}; it names {unknown:?}, which the code does not give"
    );
}

/// The quoted strings of the function `name` in a source file, by the text of the file.
fn strings_of_function(source: &str, name: &str) -> Vec<String> {
    let from = source
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("no function {name}"));
    let rest = &source[from..];
    // To the function's closing brace at column 0, or the end of the constant list.
    let end = rest.find("\n}\n").unwrap_or(rest.len());
    rest[..end]
        .split('"')
        .enumerate()
        .filter(|(i, _)| i % 2 == 1)
        .map(|(_, s)| s.to_owned())
        .collect()
}

/// REQ-CONF-011 (§13.3): the Linux read set the page states is the runtime's.
#[test]
fn req_conf_011_the_linux_read_set_of_the_page_is_the_runtimes() {
    let Some(section) = section() else {
        eprintln!("skipped: the external design is not in this source tree");
        return;
    };
    let Ok(app) = std::fs::read_to_string(root().join("crates/mimlys/src/app.rs")) else {
        eprintln!("skipped: the sources are not in this tree");
        return;
    };
    let text = paragraph(&section, "The Linux read set (REQ-CONF-011) is:");
    let listed: BTreeSet<String> = strings_of_function(&app, "system_read_paths")
        .into_iter()
        .filter(|s| s.starts_with('/'))
        .collect();
    assert!(
        listed.contains("/usr") && listed.contains("/lib64"),
        "{listed:?}"
    );
    // The page names the directories, and the random and zero devices in words.
    let page = absolute(backticked(&text));
    let directories: BTreeSet<String> = listed
        .iter()
        .filter(|p| !p.starts_with("/dev/"))
        .cloned()
        .collect();
    let named_directories: BTreeSet<String> = page
        .iter()
        .filter(|p| !p.starts_with("/etc") && !p.starts_with("/opt") && !p.starts_with("/proc"))
        .cloned()
        .collect();
    hold("Linux read set", &directories, &named_directories);
    assert!(
        listed.contains("/dev/urandom")
            && listed.contains("/dev/random")
            && listed.contains("/dev/zero"),
        "the devices are the random and zero devices the page names in words"
    );
    assert!(
        text.contains("the random and zero devices"),
        "§13.3 names the random and zero devices"
    );
    // What the page says the set has nothing of.
    for absent in ["/etc", "/opt", "/proc"] {
        assert!(
            !listed.iter().any(|p| p == absent),
            "the page says the read set has nothing of {absent}"
        );
    }
    // The dependency step's own `/etc` files.
    let extra_text = paragraph(&section, "Of `/etc`, only the dependency step's own worker");
    let extra_page: BTreeSet<String> = absolute(backticked(&format!(
        "{extra_text}\n{}",
        paragraph(&section, "and, **unmeasured**")
    )))
    .into_iter()
    .filter(|p| p.starts_with("/etc/"))
    .collect();
    let all_strings = {
        let from = app.find("/etc/resolv.conf").expect("the extra list");
        let rest = &app[from.saturating_sub(200)..];
        let end = rest.find("];").unwrap_or(rest.len());
        rest[..end]
            .split('"')
            .enumerate()
            .filter(|(i, _)| i % 2 == 1)
            .map(|(_, s)| s.to_owned())
            .filter(|s| s.starts_with("/etc/"))
            .collect::<BTreeSet<String>>()
    };
    hold(
        "Linux dependency step's /etc files",
        &all_strings,
        &extra_page,
    );
}
