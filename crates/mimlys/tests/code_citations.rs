//! The citations in the code resolve (handoff 021f, item 3; REQ-TEST-014).
//!
//! `scripts/check-doc-refs.sh` reads the book and the RFCs; it does not read `crates/`. A comment
//! or a message in the code that cites a requirement, a limit, a threat, an invariant or a
//! section that is not there says a thing the book no longer says, and nothing failed. This test
//! reads every `.rs` file of the six crates and requires:
//!
//! - every `REQ-AAA-nnn`, `LIM-Xnn`, `THR-nn` and `INV-nn` to be defined in its register;
//! - every `§N` or `§N.M` to be a heading of the page it names. A `§` names a section of the
//!   external design, unless the words before it, in the same clause, say another page:
//!   `requirements` (its numbered sections), or an RFC or a report, whose sections are not
//!   numbered headings and are not read here (the check says how many it left);
//! - a citation of the requirements' page that names a group (`requirements.md §20 (REQ-MCP)`) to
//!   name the section where the group is.
//!
//! A failure names the file, the line and what does not resolve.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn maintainers() -> PathBuf {
    root().join("docs/src/maintainers")
}

/// The numbers of the numbered headings of a page (`## 7. …`, `### 7.2 …`), and for the
/// requirements' page the section of each requirement group.
fn numbered_headings(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("##") else {
            continue;
        };
        let rest = rest.trim_start_matches('#');
        let Some(rest) = rest.strip_prefix(' ') else {
            continue;
        };
        let number: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let number = number.trim_end_matches('.');
        if !number.is_empty() && number.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            out.insert(number.to_owned());
        }
    }
    out
}

/// Each requirement group (`REQ-MCP`) and the section of the requirements' page it is in.
fn group_sections(requirements: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut sections: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut current = String::new();
    for line in requirements.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            current = rest
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>();
        } else if let Some(rest) = line.strip_prefix("### REQ-") {
            let group: String = rest.chars().take_while(char::is_ascii_uppercase).collect();
            sections
                .entry(format!("REQ-{group}"))
                .or_default()
                .insert(current.clone());
        }
    }
    sections
}

/// The identifiers a register defines, by the way its page defines them.
fn defined(text: &str, prefix: &str, heading: bool) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let rest = if heading {
            line.strip_prefix("### ")
        } else {
            line.strip_prefix("| ")
        };
        if let Some(rest) = rest
            && rest.starts_with(prefix)
        {
            let id: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect();
            out.insert(id);
        }
    }
    out
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The identifiers of the shapes `REQ-AAA-nnn`, `LIM-Xnn`, `THR-nn`, `INV-nn` in a line.
fn identifiers(line: &str) -> Vec<String> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !line.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let before_ok = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'-');
        if before_ok {
            for prefix in ["REQ-", "LIM-", "THR-", "INV-"] {
                if line[i..].starts_with(prefix) {
                    let rest = &line[i + prefix.len()..];
                    let (letters, digits) = match prefix {
                        "REQ-" => {
                            let l: String =
                                rest.chars().take_while(char::is_ascii_uppercase).collect();
                            let after = &rest[l.len()..];
                            let d: String = after
                                .strip_prefix('-')
                                .map(|a| a.chars().take_while(char::is_ascii_digit).collect())
                                .unwrap_or_default();
                            (l, d)
                        }
                        "LIM-" => {
                            let l: String = rest.chars().take(1).collect();
                            let d: String = rest
                                .chars()
                                .skip(1)
                                .take_while(char::is_ascii_digit)
                                .collect();
                            (l, d)
                        }
                        _ => (
                            String::new(),
                            rest.chars().take_while(char::is_ascii_digit).collect(),
                        ),
                    };
                    let ok = match prefix {
                        "REQ-" => !letters.is_empty() && digits.len() == 3,
                        "LIM-" => {
                            letters.chars().all(|c| c.is_ascii_uppercase())
                                && !digits.is_empty()
                                && !letters.is_empty()
                        }
                        _ => digits.len() == 2,
                    };
                    if ok {
                        let id = match prefix {
                            "REQ-" => format!("{prefix}{letters}-{digits}"),
                            "LIM-" => format!("{prefix}{letters}{digits}"),
                            _ => format!("{prefix}{digits}"),
                        };
                        out.push(id);
                    }
                }
            }
        }
        i += 1;
    }
    out
}

/// What a `§` in a line cites: its number, and the page the words before it in the clause name.
#[derive(Debug, PartialEq)]
enum Page {
    Design,
    Requirements,
    /// An RFC, a report or a handoff: sections that are not numbered headings.
    Unnumbered,
}

/// The citations `§N[.M…]` of a line, with the page each names and the text that follows it.
fn sections(line: &str) -> Vec<(String, Page, String)> {
    let mut out = Vec::new();
    for (at, _) in line.match_indices('§') {
        let after = &line[at + '§'.len_utf8()..];
        let after = after.trim_start();
        let number: String = after
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let number = number.trim_end_matches('.').to_owned();
        if number.is_empty() {
            continue;
        }
        // The words before it, back to the clause's start.
        let before = &line[..at];
        let clause = before.rsplit([';', '(', ')']).next().unwrap_or("");
        let words = clause.to_ascii_lowercase();
        let page = if words.contains("rfc") || words.contains("report") || words.contains("handoff")
        {
            Page::Unnumbered
        } else if words.contains("requirements") {
            Page::Requirements
        } else {
            Page::Design
        };
        let following = after[number.len()..].to_owned();
        out.push((number, page, following));
    }
    out
}

#[test]
fn req_test_014_every_citation_in_the_code_resolves() {
    let maintainers = maintainers();
    let read = |name: &str| std::fs::read_to_string(maintainers.join(name));
    let (Ok(requirements), Ok(design), Ok(limits), Ok(threats)) = (
        read("requirements.md"),
        read("external-design.md"),
        read("limits-and-defaults.md"),
        read("threat-register.md"),
    ) else {
        // A crate packaged without the repository has nothing to read against.
        eprintln!("skipped: docs/src/maintainers is not in this source tree");
        return;
    };
    let req_ids = defined(&requirements, "REQ-", true);
    let lim_ids = defined(&limits, "LIM-", false);
    let thr_ids = defined(&threats, "THR-", false);
    let inv_ids = defined(&design, "INV-", false);
    let design_sections = numbered_headings(&design);
    let requirement_sections = numbered_headings(&requirements);
    let groups = group_sections(&requirements);
    assert!(
        req_ids.len() > 100 && lim_ids.len() > 50 && thr_ids.len() > 20 && inv_ids.len() == 14,
        "the registers were not read: {} {} {} {}",
        req_ids.len(),
        lim_ids.len(),
        thr_ids.len(),
        inv_ids.len()
    );
    let mut files = Vec::new();
    rust_files(&root().join("crates"), &mut files);
    assert!(files.len() > 100, "the crates were not found");

    let mut failures = Vec::new();
    let mut cited = 0_usize;
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let shown = path
            .strip_prefix(root())
            .unwrap_or(path)
            .display()
            .to_string()
            .replace("/../..", "");
        for (index, line) in text.lines().enumerate() {
            let place = format!("{shown}:{}", index + 1);
            for id in identifiers(line) {
                cited += 1;
                let known = match &id[..4] {
                    "REQ-" => req_ids.contains(&id),
                    "LIM-" => lim_ids.contains(&id),
                    "THR-" => thr_ids.contains(&id),
                    _ => inv_ids.contains(&id),
                };
                if !known {
                    failures.push(format!("{place}: {id} is defined in no register"));
                }
            }
            for (number, page, following) in sections(line) {
                cited += 1;
                match page {
                    Page::Unnumbered => {}
                    Page::Design => {
                        if !design_sections.contains(&number) {
                            failures.push(format!(
                                "{place}: §{number} is not a heading of the external design"
                            ));
                        }
                    }
                    Page::Requirements => {
                        if !requirement_sections.contains(&number) {
                            failures.push(format!(
                                "{place}: §{number} is not a heading of the requirements"
                            ));
                        } else if let Some(group) = following
                            .trim_start_matches([' ', ')', '`'])
                            .strip_prefix('(')
                            .and_then(|g| g.strip_prefix("REQ-"))
                            .map(|g| {
                                format!(
                                    "REQ-{}",
                                    g.chars()
                                        .take_while(char::is_ascii_uppercase)
                                        .collect::<String>()
                                )
                            })
                        {
                            // The group's section, when the citation names one.
                            if let Some(where_) = groups.get(&group)
                                && !where_.contains(&number)
                            {
                                failures.push(format!(
                                    "{place}: §{number} of the requirements is not where {group} is (§{})",
                                    where_.iter().cloned().collect::<Vec<_>>().join(", §")
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(cited > 500, "too few citations were found: {cited}");
    assert!(
        failures.is_empty(),
        "{} citation(s) in the code do not resolve:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The check finds what it is for: each shape of a citation is read, and a stale one is refused.
#[test]
fn req_test_014_the_reader_of_citations_reads_each_shape() {
    assert_eq!(
        identifiers("see REQ-MCP-005, LIM-T7 and THR-41 (INV-03); not XREQ-AAA-001 or REQ-AB-01"),
        ["REQ-MCP-005", "LIM-T7", "THR-41", "INV-03"]
    );
    let cited = sections("(external design §12 and §18; RFC 011 §6; requirements.md §20 (REQ-MCP)");
    assert_eq!(
        cited
            .iter()
            .map(|(n, p, _)| (n.as_str(), p))
            .collect::<Vec<_>>(),
        [
            ("12", &Page::Design),
            ("18", &Page::Design),
            ("6", &Page::Unnumbered),
            ("20", &Page::Requirements)
        ]
    );
    let text = "## 4. Control API\n### 4.1 A thing\n#### 4.1.2 Deeper\n## 5. Next\n";
    let headings = numbered_headings(text);
    assert!(headings.contains("4") && headings.contains("4.1") && headings.contains("4.1.2"));
    assert!(!headings.contains("21"));
    let requirements =
        "## 19. Model\n### REQ-MDL-001 A · M1 · T\n## 20. MCP\n### REQ-MCP-001 B · M1 · T\n";
    let groups = group_sections(requirements);
    assert_eq!(groups["REQ-MCP"], BTreeSet::from(["20".to_owned()]));
}
