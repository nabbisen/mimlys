//! `mimlys init [--engine llama-server|ollama|other] [--url URL] [--model NAME] [--yes]`
//! (REQ-CLI-012; external design §19.6; RFC 018, decision 6): a first configuration for a model on
//! this machine.
//!
//! **It never changes a file.** The path is the one `check` reads. A file there, of any kind, is
//! named and left as it is; the new one is written whole beside it and moved into place by a link
//! that fails when one appeared meanwhile ([`write_new`]).
//!
//! **It looks only at this machine, and only when the person agrees.** A look is the listing of the
//! models and the engine's own read-only reports of its context
//! ([`mimlys_model::openai::OpenAiBackend::look`], within LIM-M4), at an address that the locality
//! rule (REQ-SEC-010) calls loopback; any other address is refused before anything is sent. **A
//! look sends no completion request** (one loads the model in Ollama): only the fitness probe
//! does, after the person agreed to it.
//!
//! **The interpreter and the probe are the commands' own code,** `interpreters install` and
//! `model probe`, called on the runtime of the file just written.

use crate::app::{App, AppError, Fault};
use crate::config::Config;
use crate::messages::first_hour as words;
use crate::output::Output;
use crate::prompt::{Interaction, StdinLines, Terminal};
use mimlys_core::limits::{LIM_E2_PROBE_STEPS, LIM_E3_PROBE_MS};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The commented file, as a person reads it. `@BACKEND@` is the engine's section: the section
/// itself when the person chose a model, and its commented form for "none yet". One constant:
/// `check` accepts both renderings (a test parses and checks them).
pub const TEMPLATE: &str = "\
# The configuration of mimlys, written by `mimlys init`. mimlys never changes this file
# afterwards: it is yours to edit. `mimlys check` validates it and prints what it says.
# The book explains every key: Configuration, in the published book
# (https://nabbisen.github.io/mimlys/).

config_version = 2

# The model mimlys asks for each decision. mimlys never downloads a model: your engine serves it.
@BACKEND@
# How mimlys runs. These are examples: remove the # in front of a line to change its default.
# [runtime]
# serve = \"manual\"          # \"on_demand\": the first command that finds no daemon starts one
# admission_slots = 2       # how many tool executions of yours may run at once, across every mimlys
";

/// The engine's section, commented, for "none yet".
const BACKEND_COMMENTED: &str = "\
# To use your engine, remove the first # of each line below and set `url` and `model`.
# [backends.default]
# # The protocol: llama-server, Ollama and most local servers speak the OpenAI-compatible one.
# kind = \"openai_compatible\"
# # Where the engine listens. It must be on this machine (localhost, 127.x.x.x or ::1).
# # llama-server: http://127.0.0.1:8080/v1   Ollama: http://127.0.0.1:11434/v1
# url = \"http://127.0.0.1:8080/v1\"
# # The model, as the engine names it (`mimlys status` names those it lists when this one is not).
# model = \"the-name-your-engine-lists\"

";

/// Which engine the person named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    /// llama-server (llama.cpp).
    LlamaServer,
    /// Ollama.
    Ollama,
    /// Another server with the OpenAI-compatible API, on this machine.
    Other,
}

impl Engine {
    /// The word of `--engine` and of the document.
    pub fn word(self) -> &'static str {
        match self {
            Engine::LlamaServer => "llama-server",
            Engine::Ollama => "ollama",
            Engine::Other => "other",
        }
    }

    fn default_url(self) -> Option<&'static str> {
        match self {
            Engine::LlamaServer => Some(words::LLAMA_SERVER_URL),
            Engine::Ollama => Some(words::OLLAMA_URL),
            Engine::Other => None,
        }
    }
}

/// What `mimlys init` takes.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// `--engine`.
    pub engine: Option<Engine>,
    /// `--url`.
    pub url: Option<String>,
    /// `--model`.
    pub model: Option<String>,
    /// `--yes`.
    pub yes: bool,
    /// The person can be asked: a terminal on standard input and output, and not `--json`.
    pub interactive: bool,
}

/// What a look found at the engine's address.
#[derive(Clone, Debug, Default)]
struct Listing {
    /// It answered.
    reached: bool,
    /// The models it lists.
    models: Vec<String>,
    /// The model the look was made for: the engine's report of its context can depend on it
    /// (Ollama's), and the person has not always chosen one when the look is made.
    model: String,
    /// What the engine reports of its context, when it does.
    context: Context,
}

/// What an engine reports of its context (the look's, or one read after the probe).
#[derive(Clone, Copy, Debug, Default)]
struct Context {
    tokens: Option<u64>,
    engine: Option<mimlys_model::openai::context::Engine>,
    slots: Option<u64>,
}

/// The engine and the model of the file, when the person chose one.
#[derive(Clone, Debug)]
struct Chosen {
    engine: Engine,
    url: String,
    model: String,
}

/// The renderings of [`TEMPLATE`]: with the engine's section, or with it commented.
pub fn render(chosen: Option<(&str, &str)>) -> String {
    let quoted = |text: &str| toml::Value::String(text.to_owned()).to_string();
    let backend = match chosen {
        Some((url, model)) => format!(
            "[backends.default]\n\
             # The protocol: llama-server, Ollama and most local servers speak the OpenAI-compatible one.\n\
             kind = \"openai_compatible\"\n\
             # Where the engine listens. It must be on this machine (localhost, 127.x.x.x or ::1).\n\
             url = {}\n\
             # The model, as the engine names it.\n\
             model = {}\n\n",
            quoted(url),
            quoted(model)
        ),
        None => BACKEND_COMMENTED.to_owned(),
    };
    TEMPLATE.replace("@BACKEND@\n", &backend)
}

/// The path init writes: the one `check` reads (`--config FILE`, else `MIMLYS_CONFIG`, else the
/// platform's), whether a file is there or not.
fn path_of(explicit: Option<&Path>) -> Result<PathBuf, AppError> {
    if let Some(path) = explicit {
        return Ok(path.to_path_buf());
    }
    if let Some(path) = std::env::var_os(crate::config::CONFIG_ENV).filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    Config::default_path().ok_or_else(|| AppError::Io {
        detail: words::INIT_NO_PLACE.to_owned(),
        fault: Fault::InvalidRequest,
    })
}

fn refuse(detail: String) -> AppError {
    AppError::Io {
        detail,
        fault: Fault::InvalidRequest,
    }
}

/// Whether anything is at `path`, a dangling link and a directory included.
fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Writes `text` as a new file at `path`: whole, beside it, and moved into place by a link, which
/// fails when a file appeared meanwhile; never an overwrite. The file's mode is 0600 on Unix, and
/// the folder, when this makes it, is private as the data directory is.
fn write_new(path: &Path, text: &str) -> Result<(), AppError> {
    let io = |what: &str, e: std::io::Error| AppError::Io {
        detail: format!(
            "cannot {what} {}: {e}; check that the folder may be written, or choose another with `mimlys init --config FILE`",
            crate::messages::path_text(path)
        ),
        fault: Fault::Internal,
    };
    let folder = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    if !folder.exists() {
        mimlys_exec::confine::create_private_dir(&folder)
            .map_err(|e| crate::app::data_dir_error(&folder, e))?;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let beside = folder.join(format!(".{name}.init-{}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&beside)
        .map_err(|e| io("write a file beside", e))?;
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written {
        let _ = std::fs::remove_file(&beside);
        return Err(io("write", e));
    }
    // The link fails when the name is taken: a file that appeared meanwhile is never replaced.
    let placed = std::fs::hard_link(&beside, path);
    let _ = std::fs::remove_file(&beside);
    match placed {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(refuse(words::init_file_appeared(path)))
        }
        Err(_) if !exists(path) => {
            // A filesystem with no links: create the name whole, still never over a file.
            let mut file = options.open(path).map_err(|e| match e.kind() {
                std::io::ErrorKind::AlreadyExists => refuse(words::init_file_appeared(path)),
                _ => io("write", e),
            })?;
            file.write_all(text.as_bytes())
                .and_then(|()| file.sync_all())
                .map_err(|e| io("write", e))
        }
        Err(e) => Err(io("move the new file into place at", e)),
    }
}

/// An address that is on this machine, or the refusal; the address as written.
fn loopback(url: &str) -> Result<(), AppError> {
    match crate::backends::host_of(url) {
        Ok(host) if host.loopback => Ok(()),
        Ok(host) => Err(refuse(words::init_not_loopback(url, &host.text))),
        Err(problem) => Err(refuse(words::init_bad_url(&problem.to_string()))),
    }
}

/// A look at the engine at `url` (for `model`, when it is known): the listing of its models and
/// its own read-only reports of its context, within LIM-M4, at that address only
/// ([`mimlys_model::openai::OpenAiBackend::look`]). **It sends no completion request**: one loads
/// the model in Ollama, and the person agreed to a look, not to a load. The fitness probe, after
/// the person agreed to it, is the only thing here that sends one.
async fn look(url: &str, model: Option<&str>) -> Listing {
    use mimlys_model::openai::{Mode, OpenAiBackend, OpenAiConfig, TransportMode};
    let model = model.unwrap_or_default().to_owned();
    let backend = OpenAiBackend::new(OpenAiConfig {
        url: url.to_owned(),
        model: model.clone(),
        api_key: None,
        timeout_ms: mimlys_core::limits::LIM_M1_REQUEST_MS,
        max_tokens: mimlys_core::limits::LIM_M2_MAX_TOKENS,
        temperature: 0.0,
        structured_output: Mode::None,
        decision_transport: TransportMode::Envelope,
        locality: mimlys_core::spi::Locality::Local,
    });
    let found = backend.look().await;
    Listing {
        reached: found.reachable,
        models: found.listed_models,
        model,
        context: Context {
            tokens: found.context_tokens,
            engine: found.context_engine,
            slots: found.context_slots,
        },
    }
}

/// The pinned JavaScript module's address and the start of its hash, for the question.
fn interpreter_source() -> Option<(String, String)> {
    let pinned = mimlys_exec::interpreters::pinned("javascript")?;
    let sha: String = pinned.sha256.chars().take(12).collect();
    Some((pinned.url.to_owned(), format!("{sha}...")))
}

/// What the questions (or the flags) decided.
struct Answers {
    chosen: Option<Chosen>,
    /// The listing, when the engine was looked at.
    listing: Option<Listing>,
    install_interpreter: bool,
    run_probe: bool,
}

/// `mimlys init`.
pub async fn run(
    explicit_config: Option<&Path>,
    options: Options,
    json: bool,
) -> Result<(), AppError> {
    let path = path_of(explicit_config)?;
    if exists(&path) {
        return Err(refuse(words::init_file_exists(&path)));
    }
    let shown = if json {
        Output::muted()
    } else {
        Output::new(false)
    };
    let answers = if options.interactive {
        for line in words::init_intro(&path) {
            shown.line(line);
        }
        ask(&options, shown).await?
    } else {
        from_flags(&options).await?
    };
    // Everything is decided: nothing has been written until now, and a refusal above left no trace.
    let text = render(
        answers
            .chosen
            .as_ref()
            .map(|c| (c.url.as_str(), c.model.as_str())),
    );
    write_new(&path, &text)?;
    shown.line(words::init_written(&path));
    let Some(chosen) = &answers.chosen else {
        for line in words::init_none_yet() {
            shown.line(line);
        }
        Output::new(json).value(&serde_json::json!({
            "path": path.to_string_lossy(),
            "engine": "none",
            "url": null,
            "model": null,
            "look": "not_asked",
            "models_listed": null,
            "interpreter": "skipped",
            "probe": "skipped",
        }));
        return Ok(());
    };
    shown.line(words::init_engine_line(
        chosen.engine.word(),
        &chosen.url,
        &chosen.model,
    ));
    match &answers.listing {
        Some(listing) if listing.reached => {
            if listing
                .models
                .iter()
                .any(|m| mimlys_model::openai::model_matches(m, &chosen.model))
            {
                shown.line(words::init_detected(listing.models.len()));
            } else {
                shown.line(words::init_not_listed(&chosen.model));
            }
        }
        Some(_) => shown.line(words::init_was_not_reached()),
        None => shown.line(words::init_not_looked()),
    }
    let reached = answers.listing.as_ref().is_some_and(|l| l.reached);
    let (interpreter, probe) = follow_up(&path, &answers, reached, shown).await;
    // The engine is said not to run only when it was looked at and did not answer.
    shown.line(match &answers.listing {
        Some(listing) if listing.reached => words::INIT_NEXT_RUN,
        Some(_) => words::INIT_NEXT_STATUS,
        None => words::INIT_NEXT_NOT_LOOKED,
    });
    Output::new(json).value(&serde_json::json!({
        "path": path.to_string_lossy(),
        "engine": chosen.engine.word(),
        "url": chosen.url,
        "model": chosen.model,
        "look": match &answers.listing {
            None => "not_asked",
            Some(l) if l.reached => "answered",
            Some(_) => "no_answer",
        },
        "models_listed": answers.listing.as_ref().filter(|l| l.reached).map(|l| l.models.clone()),
        "interpreter": interpreter,
        "probe": probe,
    }));
    Ok(())
}

/// The flags answer the questions (no terminal, or `--json`).
async fn from_flags(options: &Options) -> Result<Answers, AppError> {
    let Some(engine) = options
        .engine
        .or_else(|| options.url.as_ref().map(|_| Engine::Other))
    else {
        // No engine: "none yet". A model with nothing to put it on is a mistake.
        if options.model.is_some() {
            return Err(refuse(words::INIT_MODEL_NEEDS_ENGINE.to_owned()));
        }
        return Ok(Answers {
            chosen: None,
            listing: None,
            install_interpreter: false,
            run_probe: false,
        });
    };
    let url = match (&options.url, engine.default_url()) {
        (Some(url), _) => url.clone(),
        (None, Some(default)) => default.to_owned(),
        (None, None) => return Err(refuse(words::INIT_OTHER_NEEDS_URL.to_owned())),
    };
    // Refused before anything is sent: an address that is not this machine's is never looked at.
    loopback(&url)?;
    // Looking is the person's to agree to: `--yes`, or naming the model themselves, which needs
    // no look.
    let listing = if options.yes {
        Some(look(&url, options.model.as_deref()).await)
    } else {
        None
    };
    let model = match (&options.model, &listing) {
        (Some(model), _) => model.clone(),
        (None, None) => return Err(refuse(words::init_needs_model_or_yes(&url))),
        (None, Some(l)) if !l.reached => {
            return Err(refuse(words::init_not_reached_no_model(&url)));
        }
        (None, Some(l)) => match l.models.as_slice() {
            [] => return Err(refuse(words::init_lists_nothing(&url))),
            [one] => one.clone(),
            many => return Err(refuse(words::init_several_models(&url, many))),
        },
    };
    Ok(Answers {
        chosen: Some(Chosen { engine, url, model }),
        listing,
        install_interpreter: options.yes,
        run_probe: options.yes,
    })
}

/// The questions of a terminal, in the order of external design §19.6.
async fn ask(options: &Options, shown: Output) -> Result<Answers, AppError> {
    let mut terminal = Terminal::on_standard_streams(true);
    let ended = || refuse("init was not answered, so it wrote nothing".to_owned());
    // 1. Which engine. Flags given with a terminal answer their questions.
    let engine = match options
        .engine
        .or_else(|| options.url.as_ref().map(|_| Engine::Other))
    {
        Some(engine) => Some(engine),
        None => {
            for line in words::init_which_engine() {
                shown.line(line);
            }
            loop {
                let line = terminal.ask(words::INIT_CHOOSE_ENGINE).ok_or_else(ended)?;
                match line.trim().to_ascii_lowercase().as_str() {
                    "1" | "llama-server" | "llama.cpp" => break Some(Engine::LlamaServer),
                    "2" | "ollama" => break Some(Engine::Ollama),
                    "3" | "other" => break Some(Engine::Other),
                    "4" | "none" => break None,
                    _ => shown.line(words::INIT_CHOOSE_ENGINE_AGAIN),
                }
            }
        }
    };
    let Some(engine) = engine else {
        return Ok(Answers {
            chosen: None,
            listing: None,
            install_interpreter: false,
            run_probe: false,
        });
    };
    // 2. Whether to look for it, at the engine's address, on this machine only.
    let url = match (&options.url, engine.default_url()) {
        (Some(url), _) => {
            loopback(url)?;
            url.clone()
        }
        (None, Some(default)) => default.to_owned(),
        (None, None) => loop {
            let line = terminal.ask(words::INIT_TYPE_URL).ok_or_else(ended)?;
            let line = line.trim().to_owned();
            match loopback(&line) {
                Ok(()) => break line,
                Err(e) => shown.line(e.to_string()),
            }
        },
    };
    shown.line("");
    let looked = options.yes || terminal.confirm(&words::init_look_for_it(&url));
    let listing = if looked {
        Some(look(&url, options.model.as_deref()).await)
    } else {
        None
    };
    // 3. Which model, from those the engine lists; the name typed when none can be chosen.
    let model = match (&options.model, &listing) {
        (Some(model), _) => model.clone(),
        (None, Some(l)) if l.reached && l.models.len() == 1 => {
            if terminal.confirm(&words::init_use_the_one(&l.models[0])) {
                l.models[0].clone()
            } else {
                type_a_model(&mut terminal, shown, ended)?
            }
        }
        (None, Some(l)) if l.reached && l.models.len() > 1 => {
            for line in words::init_pick_a_model(&l.models) {
                shown.line(line);
            }
            let answer = terminal
                .ask(&words::init_choose_model(l.models.len()))
                .ok_or_else(ended)?;
            let answer = answer.trim();
            match answer.parse::<usize>() {
                Ok(n) if (1..=l.models.len()).contains(&n) => l.models[n - 1].clone(),
                _ if !answer.is_empty() => answer.to_owned(),
                _ => type_a_model(&mut terminal, shown, ended)?,
            }
        }
        (None, Some(l)) if !l.reached => {
            shown.line(words::init_not_reached(&url));
            type_a_model(&mut terminal, shown, ended)?
        }
        (None, Some(_)) => {
            shown.line(words::INIT_LISTS_NONE);
            type_a_model(&mut terminal, shown, ended)?
        }
        (None, _) => type_a_model(&mut terminal, shown, ended)?,
    };
    // 4. The interpreter, named with where it comes from and what it is checked against.
    shown.line("");
    let install_interpreter = options.yes
        || match interpreter_source() {
            Some((address, sha)) => {
                terminal.confirm(&words::init_install_interpreter(&address, &sha))
            }
            None => false,
        };
    // 5. The fitness probe, when the engine answers.
    let reached = listing.as_ref().is_some_and(|l| l.reached);
    let run_probe = reached
        && (options.yes
            || terminal.confirm(&words::init_run_probe(
                LIM_E2_PROBE_STEPS,
                LIM_E3_PROBE_MS / 1000,
                &model,
            )));
    shown.line("");
    Ok(Answers {
        chosen: Some(Chosen { engine, url, model }),
        listing,
        install_interpreter,
        run_probe,
    })
}

/// Asks for a model's name until one is typed.
fn type_a_model(
    terminal: &mut Terminal<StdinLines, std::io::Stdout>,
    shown: Output,
    ended: impl Fn() -> AppError,
) -> Result<String, AppError> {
    loop {
        let line = terminal.ask(words::INIT_TYPE_MODEL).ok_or_else(&ended)?;
        let line = line.trim();
        if line.is_empty() {
            shown.line(words::INIT_MODEL_EMPTY);
        } else {
            return Ok(line.to_owned());
        }
    }
}

/// The warning for an engine whose reported context is below what a request can need, with the
/// book's page; nothing when it is enough, or when the engine reports none (`status` reads it
/// later: an unknown context is never guessed).
fn context_warning(context: Context, need: Option<u64>) -> Option<[String; 2]> {
    let (tokens, need) = (context.tokens?, need?);
    mimlys_model::openai::context::is_too_small(Some(tokens), need).then(|| {
        [
            crate::messages::context_too_small_warning(context.engine, tokens, need, context.slots),
            words::INIT_CONTEXT_BOOK.to_owned(),
        ]
    })
}

/// What follows the file: the engine's context, the interpreter and the probe, on the runtime of
/// the file just written. Returns the document's `interpreter` and `probe` words. None of it can
/// fail init: the file is written, and what could not be done is said.
///
/// **The context comes from a look, never from a completion:** from the look the person agreed
/// to (made again for the model that was chosen, when the engine's report can depend on it), and,
/// for an engine that reports its context only once the model is loaded, from a look after the
/// probe the person agreed to, which loaded it. With neither, nothing is said.
async fn follow_up(
    path: &Path,
    answers: &Answers,
    reached: bool,
    shown: Output,
) -> (&'static str, String) {
    let loaded = match Config::load(Some(path)) {
        Ok(loaded) => loaded,
        Err(e) => {
            let why = e.to_string();
            shown.line(words::init_probe_not_started(&why));
            return ("skipped", "skipped".to_owned());
        }
    };
    // What a request can need, with the transport unsettled (the larger need), as the file says.
    let need = loaded.config.default_backend().ok().map(|section| {
        mimlys_model::openai::context::need_tokens(section.context_chars, section.max_tokens, None)
    });
    let mut context_known = false;
    if reached && let (Some(chosen), Some(listing)) = (&answers.chosen, &answers.listing) {
        use mimlys_model::openai::context::Engine;
        // A llama-server holds one model, so its report is the same for any; Ollama's is of the
        // model named, which the look may have been made before the person chose.
        let for_this_model = listing.model == chosen.model
            || (listing.context.engine == Some(Engine::LlamaCpp)
                && listing.context.tokens.is_some());
        let context = if for_this_model {
            listing.context
        } else {
            look(&chosen.url, Some(&chosen.model)).await.context
        };
        context_known = context.tokens.is_some();
        if let Some(lines) = context_warning(context, need) {
            for line in lines {
                shown.line(line);
            }
        }
    }
    if !answers.install_interpreter && !(answers.run_probe && reached) {
        shown.line(words::init_interpreter_skipped());
        if answers.run_probe {
            shown.line(words::init_probe_skipped("the engine did not answer"));
        }
        return ("skipped", "skipped".to_owned());
    }
    // The runtime of this file is opened as any command opens it (embedded); a store that another
    // runtime holds is said, and the commands wait for the person.
    let app = match App::open(loaded) {
        Ok(app) => app,
        Err(e) => {
            shown.line(words::init_probe_not_started(&e.to_string()));
            if !answers.install_interpreter {
                shown.line(words::init_interpreter_skipped());
            }
            return ("skipped", "skipped".to_owned());
        }
    };
    // The store's lock is ours, as for any embedded command that writes (§19.5).
    app.remove_stale_socket();
    let interpreter = if answers.install_interpreter {
        install_interpreter(&app, shown)
    } else {
        shown.line(words::init_interpreter_skipped());
        "skipped"
    };
    let probe = if answers.run_probe && reached {
        let class = run_probe(&app, shown).await;
        // The probe loaded the model: an engine that said nothing of its context before may say it
        // now. A look again, which asks for no completion.
        if !context_known
            && let Some(chosen) = &answers.chosen
            && let Some(lines) =
                context_warning(look(&chosen.url, Some(&chosen.model)).await.context, need)
        {
            for line in lines {
                shown.line(line);
            }
        }
        class
    } else {
        if answers.run_probe {
            shown.line(words::init_probe_skipped("the engine did not answer"));
        }
        "skipped".to_owned()
    };
    let _ = app.close();
    (interpreter, probe)
}

/// `interpreters install javascript`, unless it is there.
fn install_interpreter(app: &App, shown: Output) -> &'static str {
    if crate::commands::interpreters::is_installed(app, "javascript") {
        shown.line(words::init_interpreter_present());
        return "present";
    }
    match crate::commands::interpreters::install_cmd(app, "javascript", None, &shown) {
        Ok(()) => "installed",
        Err(e) => {
            // Said as the command says it; the file is written all the same.
            crate::output::diag(crate::messages::error_line(e.kind(), &e.to_string()));
            shown.line(words::init_interpreter_skipped());
            "skipped"
        }
    }
}

/// `model probe default`, and its class.
async fn run_probe(app: &App, shown: Output) -> String {
    let before = crate::probe_results::read(&app.data_dir)
        .of(crate::backends::DEFAULT)
        .map(|last| last.at.clone());
    match crate::commands::model::probe(app, Some(crate::backends::DEFAULT), &shown).await {
        Ok(()) => crate::probe_results::read(&app.data_dir)
            .of(crate::backends::DEFAULT)
            .filter(|last| Some(&last.at) != before.as_ref())
            .map_or_else(|| "skipped".to_owned(), |last| last.class.clone()),
        Err(AppError::Partial { .. }) => {
            // The engine did not answer the probe: `model probe` has said so.
            "unreachable".to_owned()
        }
        Err(e) => {
            crate::output::diag(crate::messages::error_line(e.kind(), &e.to_string()));
            "skipped".to_owned()
        }
    }
}
