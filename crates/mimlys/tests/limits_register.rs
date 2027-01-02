//! The limits register against the code (handoff 021f, item 6; REQ-TEST-014).
//!
//! The register (`docs/src/maintainers/limits-and-defaults.md`) is where a limit's value is set,
//! and the code names each in a constant whose name carries the row's identifier
//! (`LIM_T1_STEPS`, `LIM_T1_STEPS_RANGE`). The tests that use the constants hold the code to
//! itself (`Budgets::default()` to `LIM_T1_STEPS`); none reads the page. So a constant could move
//! and the row keep its old number. This test reads both and requires, for every row that has a
//! constant in the source of the six crates:
//!
//! - every constant that is a plain value (not a `_RANGE`) to be among the numbers of the row's
//!   default cell, and, when the row has one such constant, to be the cell's first number;
//! - a `_RANGE` constant (a pair) to be the pair of numbers the row's range cell gives: `1–1000`,
//!   `16 KiB – 4 MiB`, `16 – 4096 MiB` (a number with no unit takes the next one's).
//!
//! Units are read from the text: `ms`, `s`, `min`, `h`, `d` (time, compared in milliseconds),
//! `KiB`, `MiB`, `GiB` (size, compared in bytes); a constant is in milliseconds or bytes, except
//! one whose name ends in `_MIB`. A constant this test cannot evaluate (an array, an `Option`, a
//! `Duration`) is counted and left to the test that uses it. The few that do not follow the rule
//! are listed with the reason.
//!
//! A failure names the row, the constant, and the two values.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A constant the rule does not apply to, and why.
const EXCEPTIONS: [(&str, &str); 3] = [
    (
        "LIM_C2_EXCERPT_CHARS_RANGE",
        "the bound of `read_file`'s `max_chars` argument, which the default cell names (`max_chars` at most LIM-I19); the row is fixed, with no key",
    ),
    (
        "LIM_O19_CANCEL_WAIT_SLACK_MS",
        "the part of the row's sum (`LIM-O2 + 3000 ms`) that the row adds to LIM-O2; `cancel_wait_ms` adds the two, and the test of the sum is in the limits tests of the core",
    ),
    (
        "LIM_O16_SERVER_SHUTDOWN_WARN_BELOW_MS",
        "the value under which a warning is said, not the default; the range cell does not carry it",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Unit {
    /// Compared in milliseconds.
    Time,
    /// Compared in bytes.
    Size,
    Count,
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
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

/// A constant `const LIM_X<n>_NAME: TYPE = EXPR;` of the source.
struct Constant {
    name: String,
    /// `LIM-X<n>`.
    id: String,
    ty: String,
    expr: String,
}

/// The constants of the limits, read from the text of the `src` directories of the crates.
fn constants() -> Vec<Constant> {
    let mut files = Vec::new();
    let crates = root().join("crates");
    let mut dirs: Vec<_> = std::fs::read_dir(&crates)
        .map(|d| d.flatten().map(|e| e.path().join("src")).collect())
        .unwrap_or_default();
    dirs.sort();
    for dir in dirs {
        rust_files(&dir, &mut files);
    }
    let mut out = Vec::new();
    for path in files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let mut rest = text.as_str();
        while let Some(at) = rest.find("const LIM_") {
            let after = &rest[at + "const ".len()..];
            rest = &rest[at + "const LIM_".len()..];
            let name: String = after
                .chars()
                .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_')
                .collect();
            let body = &after[name.len()..];
            let Some(body) = body.strip_prefix(": ") else {
                continue;
            };
            // The type runs to the `=` that is not inside brackets; the expression to the `;`.
            let mut depth = 0_i32;
            let mut eq = None;
            for (i, c) in body.char_indices() {
                match c {
                    '[' | '(' | '<' => depth += 1,
                    ']' | ')' | '>' => depth -= 1,
                    '=' if depth == 0 => {
                        eq = Some(i);
                        break;
                    }
                    _ => {}
                }
            }
            let Some(eq) = eq else { continue };
            let ty = body[..eq].trim().to_owned();
            let value = &body[eq + 1..];
            let mut depth = 0_i32;
            let mut end = None;
            for (i, c) in value.char_indices() {
                match c {
                    '[' | '(' | '{' => depth += 1,
                    ']' | ')' | '}' => depth -= 1,
                    ';' if depth == 0 => {
                        end = Some(i);
                        break;
                    }
                    _ => {}
                }
            }
            let Some(end) = end else { continue };
            let expr = value[..end]
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            // `LIM_<letter><digits>_...`
            let tail = &name["LIM_".len()..];
            let letter = tail.chars().next().unwrap_or('?');
            let digits: String = tail[1..].chars().take_while(char::is_ascii_digit).collect();
            if !letter.is_ascii_uppercase() || digits.is_empty() {
                continue;
            }
            out.push(Constant {
                id: format!("LIM-{letter}{digits}"),
                name,
                ty,
                expr,
            });
        }
    }
    out
}

/// A small evaluator of the integer expressions the constants use: numbers (with `_` and a type
/// suffix), `*`, `+`, `-`, parentheses, `as <type>`, and other constants.
struct Eval<'a> {
    text: Vec<char>,
    at: usize,
    all: &'a BTreeMap<String, String>,
    depth: usize,
}

impl Eval<'_> {
    fn skip(&mut self) {
        while self.text.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }
    fn expr(&mut self) -> Option<i128> {
        let mut value = self.term()?;
        loop {
            self.skip();
            match self.text.get(self.at) {
                Some('+') => {
                    self.at += 1;
                    value += self.term()?;
                }
                Some('-') => {
                    self.at += 1;
                    value -= self.term()?;
                }
                _ => return Some(value),
            }
        }
    }
    fn term(&mut self) -> Option<i128> {
        let mut value = self.factor()?;
        loop {
            self.skip();
            match self.text.get(self.at) {
                Some('*') => {
                    self.at += 1;
                    value *= self.factor()?;
                }
                _ => return Some(value),
            }
        }
    }
    fn factor(&mut self) -> Option<i128> {
        self.skip();
        let c = *self.text.get(self.at)?;
        let value = if c == '(' {
            self.at += 1;
            let v = self.expr()?;
            self.skip();
            if self.text.get(self.at) != Some(&')') {
                return None;
            }
            self.at += 1;
            v
        } else if c.is_ascii_digit() {
            let mut digits = String::new();
            while let Some(&d) = self.text.get(self.at) {
                if d.is_ascii_digit() {
                    digits.push(d);
                } else if d != '_' {
                    break;
                }
                self.at += 1;
            }
            // A type suffix: `u64`, `usize`, `i64`, …
            let mut suffix = String::new();
            while let Some(&d) = self.text.get(self.at) {
                if d.is_ascii_alphanumeric() {
                    suffix.push(d);
                    self.at += 1;
                } else {
                    break;
                }
            }
            if !suffix.is_empty()
                && !["u8", "u16", "u32", "u64", "usize", "i32", "i64", "isize"]
                    .contains(&suffix.as_str())
            {
                return None;
            }
            digits.parse().ok()?
        } else if c.is_ascii_uppercase() {
            let mut name = String::new();
            while let Some(&d) = self.text.get(self.at) {
                if d.is_ascii_uppercase() || d.is_ascii_digit() || d == '_' {
                    name.push(d);
                    self.at += 1;
                } else {
                    break;
                }
            }
            let expr = self.all.get(&name)?;
            if self.depth > 8 {
                return None;
            }
            let mut inner = Eval {
                text: expr.chars().collect(),
                at: 0,
                all: self.all,
                depth: self.depth + 1,
            };
            let v = inner.expr()?;
            inner.skip();
            if inner.at != inner.text.len() {
                return None;
            }
            v
        } else {
            return None;
        };
        // `as <type>`
        self.skip();
        let rest: String = self.text[self.at..].iter().collect();
        if let Some(after) = rest.strip_prefix("as ") {
            let ty: String = after
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            self.at += (rest.len() - after.trim_start().len()) + ty.len();
        }
        Some(value)
    }
}

/// The value of an expression, if this reader can evaluate it completely.
fn evaluate(expr: &str, all: &BTreeMap<String, String>) -> Option<i128> {
    let mut eval = Eval {
        text: expr.chars().collect(),
        at: 0,
        all,
        depth: 0,
    };
    let value = eval.expr()?;
    eval.skip();
    (eval.at == eval.text.len()).then_some(value)
}

/// A pair `(a, b)` of two evaluable expressions.
fn pair(expr: &str, all: &BTreeMap<String, String>) -> Option<(i128, i128)> {
    let inner = expr.trim().strip_prefix('(')?.strip_suffix(')')?;
    let (a, b) = inner.split_once(',')?;
    Some((evaluate(a.trim(), all)?, evaluate(b.trim(), all)?))
}

/// A constant's value in the comparison's base (milliseconds, bytes, or the count itself).
fn in_base(value: i128, name: &str) -> i128 {
    if name.trim_end_matches("_RANGE").ends_with("_MIB") {
        value * (1 << 20)
    } else {
        value
    }
}

/// What a unit word multiplies by, and its kind.
fn unit_word(word: &str) -> Option<(i128, Unit)> {
    Some(match word {
        "ms" => (1, Unit::Time),
        "s" => (1000, Unit::Time),
        "min" => (60_000, Unit::Time),
        "h" => (3_600_000, Unit::Time),
        "d" => (86_400_000, Unit::Time),
        "KiB" => (1 << 10, Unit::Size),
        "MiB" => (1 << 20, Unit::Size),
        "GiB" => (1 << 30, Unit::Size),
        "bytes" | "characters" | "%" => (1, Unit::Count),
        _ => return None,
    })
}

/// A number of a cell, with the unit that follows it, if any.
#[derive(Clone, Debug, PartialEq)]
struct Quantity {
    value: i128,
    unit: Option<(i128, Unit)>,
}

impl Quantity {
    fn base(&self) -> i128 {
        self.value * self.unit.map_or(1, |(m, _)| m)
    }
}

/// The numbers of a piece of text, in order: `40`, `2 h`, `256 KiB`, `10^10`, `20 × 200`.
fn quantities(text: &str) -> Vec<Quantity> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit()
            && (i == 0
                || !(chars[i - 1].is_ascii_alphanumeric()
                    || chars[i - 1] == '-'
                    || chars[i - 1] == '_'))
        {
            let mut digits = String::new();
            while i < chars.len() && chars[i].is_ascii_digit() {
                digits.push(chars[i]);
                i += 1;
            }
            let mut value: i128 = digits.parse().unwrap_or(0);
            if chars.get(i) == Some(&'^') {
                i += 1;
                let mut exp = String::new();
                while i < chars.len() && chars[i].is_ascii_digit() {
                    exp.push(chars[i]);
                    i += 1;
                }
                value = value.pow(exp.parse().unwrap_or(1));
            }
            let mut j = i;
            while chars.get(j) == Some(&' ') {
                j += 1;
            }
            let word: String = chars[j..]
                .iter()
                .take_while(|c| c.is_ascii_alphabetic() || **c == '%')
                .collect();
            let unit = unit_word(&word);
            if unit.is_some() {
                i = j + word.chars().count();
            }
            out.push(Quantity { value, unit });
        } else {
            i += 1;
        }
    }
    out
}

/// The first `a – b` of a range cell, as two bases. A first number with no unit takes the second's.
fn range_of(cell: &str) -> Option<(i128, i128)> {
    let (left, right) = cell.split_once('–')?;
    let left = quantities(left.rsplit([',', ';']).next().unwrap_or(left));
    let right = quantities(right.split([',', ';']).next().unwrap_or(right));
    let a = left.last()?.clone();
    let b = right.first()?.clone();
    let a = if a.unit.is_none() {
        Quantity { unit: b.unit, ..a }
    } else {
        a
    };
    Some((a.base(), b.base()))
}

#[test]
fn req_test_014_the_limits_register_and_the_code_agree() {
    let page = root().join("docs/src/maintainers/limits-and-defaults.md");
    let Ok(text) = std::fs::read_to_string(&page) else {
        eprintln!("skipped: the register is not in this source tree");
        return;
    };
    // id -> [default, range]
    let mut rows: BTreeMap<String, (String, String)> = BTreeMap::new();
    for line in text.lines().filter(|l| l.starts_with("| LIM-")) {
        let cells: Vec<&str> = line
            .trim()
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        // The table of units has three columns (ID, Quantity, Unit): it is not a limit.
        if cells.len() == 3 && cells[0].starts_with("LIM-U") {
            continue;
        }
        assert!(
            cells.len() >= 5,
            "a row of the register is malformed: {line}"
        );
        rows.insert(
            cells[0].to_owned(),
            (cells[2].to_owned(), cells[3].to_owned()),
        );
    }
    assert!(
        rows.len() > 90,
        "the register was not read: {} rows",
        rows.len()
    );
    let all_constants = constants();
    assert!(all_constants.len() > 90, "the constants were not read");
    let exprs: BTreeMap<String, String> = all_constants
        .iter()
        .map(|c| (c.name.clone(), c.expr.clone()))
        .collect();

    let mut failures = Vec::new();
    let (mut compared, mut left) = (0_usize, Vec::new());
    for c in &all_constants {
        if let Some((_, reason)) = EXCEPTIONS.iter().find(|(n, _)| *n == c.name) {
            assert!(!reason.is_empty());
            continue;
        }
        let Some((default, range)) = rows.get(&c.id) else {
            failures.push(format!("{}: {} has no row in the register", c.id, c.name));
            continue;
        };
        let plain_of_row: Vec<&Constant> = all_constants
            .iter()
            .filter(|o| {
                o.id == c.id
                    && !o.name.contains("_RANGE")
                    && !EXCEPTIONS.iter().any(|(n, _)| *n == o.name)
            })
            .collect();
        if c.name.contains("_RANGE") {
            let Some((lo, hi)) = pair(&c.expr, &exprs) else {
                left.push(c.name.clone());
                continue;
            };
            let (lo, hi) = (in_base(lo, &c.name), in_base(hi, &c.name));
            compared += 1;
            match range_of(range) {
                Some((a, b)) if (a, b) == (lo, hi) => {}
                found => failures.push(format!(
                    "{}: the range of {} is ({lo}, {hi}); the row says {range:?} ({found:?})",
                    c.id, c.name
                )),
            }
        } else {
            if c.ty.starts_with('[') || c.ty.starts_with("Option") {
                left.push(c.name.clone());
                continue;
            }
            let Some(value) = evaluate(&c.expr, &exprs) else {
                left.push(c.name.clone());
                continue;
            };
            let value = in_base(value, &c.name);
            let numbers: Vec<i128> = quantities(default).iter().map(Quantity::base).collect();
            if numbers.is_empty() {
                left.push(c.name.clone());
                continue;
            }
            compared += 1;
            if !numbers.contains(&value) {
                failures.push(format!(
                    "{}: the default of {} is {value}; the row says {default:?}",
                    c.id, c.name
                ));
            } else if plain_of_row.len() == 1 && numbers[0] != value {
                failures.push(format!(
                    "{}: {} is {value}, and is not the first number of the row's default {default:?}",
                    c.id, c.name
                ));
            }
        }
    }
    assert!(compared > 70, "too few constants were compared: {compared}");
    assert!(
        failures.is_empty(),
        "the register and the code differ in {} place(s) ({compared} constants compared, {} left to their own tests: {}):\n{}",
        failures.len(),
        left.len(),
        left.join(", "),
        failures.join("\n")
    );
}

/// The readers read: a few of each shape.
#[test]
fn req_test_014_the_register_reader_reads_each_shape() {
    let all = BTreeMap::from([
        ("LIM_I19_X".to_owned(), "8000".to_owned()),
        ("LIM_A_B".to_owned(), "2 * 60 * 1000".to_owned()),
    ]);
    assert_eq!(evaluate("256 * 1024", &all), Some(262_144));
    assert_eq!(evaluate("32_000", &all), Some(32_000));
    assert_eq!(evaluate("LIM_I19_X + 1", &all), Some(8001));
    assert_eq!(evaluate("LIM_A_B as u64", &all), Some(120_000));
    assert_eq!(evaluate("1_000u64 * 2", &all), Some(2000));
    assert_eq!(evaluate("Duration::from_millis(5)", &all), None);
    assert_eq!(pair("(1, LIM_I19_X)", &all), Some((1, 8000)));
    // An identifier (`LIM-O2`) is not a number of the cell.
    let q = quantities("2 h; 256 KiB, 10^10 and 20 × 200, LIM-O2 + 3000 ms");
    assert_eq!(
        q.iter().map(Quantity::base).collect::<Vec<_>>(),
        [7_200_000, 262_144, 10_000_000_000, 20, 200, 3000]
    );
    assert_eq!(range_of("1 min – 24 h, no key"), Some((60_000, 86_400_000)));
    assert_eq!(range_of("16 – 4096 MiB"), Some((16 << 20, 4096 << 20)));
    assert_eq!(range_of("1–1000"), Some((1, 1000)));
    assert_eq!(range_of("fixed"), None);
}
