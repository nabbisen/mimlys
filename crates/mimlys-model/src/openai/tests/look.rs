//! A look at an engine (REQ-CLI-012; external design §19.6): the listing and the engine's own reports
//! of its context, and **no completion request, ever**, whatever the backend is configured with.
//! Each verdict is a state: what the look returned, and what the mock engine was asked.

use super::*;
use crate::mock::ToolsSupport;
use serde_json::json;

/// A backend configured for every request the probe would send: the decision transport `auto`,
/// which settles it with a completion, and the structured-output mode `auto`, which does too.
fn asking_backend(url: &str) -> OpenAiBackend {
    OpenAiBackend::new(OpenAiConfig {
        model: "test-model".into(),
        decision_transport: TransportMode::Auto,
        ..config(url, Mode::Auto)
    })
}

/// The lines (`METHOD /path`) the engine was sent, in order.
fn lines(server: &MockServer) -> Vec<String> {
    server.requests().into_iter().map(|r| r.line).collect()
}

fn llama() -> MockConfig {
    MockConfig {
        models: vec!["alpha".into(), "beta".into()],
        tools: ToolsSupport::Accept,
        props: Some(json!({"default_generation_settings": {"n_ctx": 4096}, "total_slots": 2})),
        ..MockConfig::default()
    }
}

/// REQ-CLI-012: the look lists the models and reads a llama.cpp's context, and sends `GET`
/// requests only: no `POST` of any kind, though the backend is configured for the transport that
/// the probe settles with a completion.
#[test]
fn req_cli_012_a_look_of_a_llama_server_sends_get_requests_only() {
    let server = MockServer::start(llama(), vec![]);
    let look = rt().block_on(asking_backend(server.url()).look());
    assert!(look.reachable);
    assert_eq!(look.listed_models, ["alpha", "beta"]);
    assert_eq!(look.context_engine, Some(context::Engine::LlamaCpp));
    assert_eq!(look.context_tokens, Some(4096));
    assert_eq!(look.context_slots, Some(2));
    let sent = lines(&server);
    assert!(
        sent.iter().all(|l| l.starts_with("GET ")),
        "a look sends GET only: {sent:?}"
    );
    assert!(
        sent.iter().any(|l| l.starts_with("GET /v1/models")),
        "{sent:?}"
    );
}

/// REQ-CLI-012: against an engine that answers as Ollama's, the look reads the Modelfile's
/// context (`POST /api/show`, which loads nothing) and never asks for a completion, and the
/// transport stays unsettled: the look settled nothing.
#[test]
fn req_cli_012_a_look_of_ollama_asks_for_no_completion_and_settles_nothing() {
    let server = MockServer::start(
        MockConfig {
            tools: ToolsSupport::Accept,
            api_show: Some(json!({"parameters": "num_ctx 1024\n"})),
            ps: Some(json!({"models": []})),
            ..MockConfig::default()
        },
        vec![],
    );
    let backend = asking_backend(server.url());
    let look = rt().block_on(backend.look());
    assert!(look.reachable);
    assert_eq!(look.context_engine, Some(context::Engine::Ollama));
    assert_eq!(look.context_tokens, Some(1024));
    let sent = lines(&server);
    assert!(
        !sent.iter().any(|l| l.contains("/chat/completions")),
        "no completion request: {sent:?}"
    );
    assert!(
        sent.iter()
            .all(|l| l.starts_with("GET ") || l.starts_with("POST /api/show")),
        "{sent:?}"
    );
    assert_eq!(backend.settled_transport(), None, "a look settles nothing");
    assert_eq!(backend.resolved_mode(), None, "nor the mode");
}

/// REQ-CLI-012: an engine that does not answer is no look: nothing is listed, and nothing of its
/// context is kept.
#[test]
fn req_cli_012_a_look_of_an_engine_that_does_not_answer_finds_nothing() {
    let backend = asking_backend("http://127.0.0.1:9/v1");
    let look = rt().block_on(backend.look());
    assert!(!look.reachable);
    assert!(look.listed_models.is_empty());
    assert_eq!(look.context_tokens, None);
    assert_eq!(look.context_engine, None);
}
