use std::env;
use std::time::Duration;

use agent::{AgentConfig, ToolError, Tools, run_agent};
use futures::future::BoxFuture;
use providers::{GenAiProvider, Message, ProviderConfig, ProviderKind, ToolCall, ToolDef};
use serde_json::json;

struct EchoTool;

impl Tools for EchoTool {
    fn definitions(&self) -> Vec<ToolDef> {
        vec![ToolDef {
            name: "ping_orbit".to_string(),
            description: "Return a fixed confirmation string for live spike testing.".to_string(),
            schema: json!({
                "type": "object",
                "properties": { "label": { "type": "string" } },
                "required": ["label"]
            }),
        }]
    }

    fn call<'a>(&'a self, call: &'a ToolCall) -> BoxFuture<'a, Result<String, ToolError>> {
        let label = call
            .arguments
            .get("label")
            .and_then(|v| v.as_str())
            .unwrap_or("ok")
            .to_string();
        Box::pin(async move { Ok(json!({ "echo": label }).to_string()) })
    }
}

async fn run_live(kind: ProviderKind, env_name: &str) {
    let key_var = format!("GMAT_TEST_{env_name}_API_KEY");
    let model_var = format!("GMAT_TEST_{env_name}_MODEL");
    let (Ok(api_key), Ok(model)) = (env::var(&key_var), env::var(&model_var)) else {
        eprintln!("skipping {env_name}: {key_var} or {model_var} not set");
        return;
    };
    if api_key.is_empty() || model.is_empty() {
        eprintln!("skipping {env_name}: {key_var} or {model_var} is empty");
        return;
    }

    let provider = GenAiProvider::new(ProviderConfig {
        kind,
        model,
        api_key,
        base_url: None,
    })
    .expect("provider init failed");
    let cfg = AgentConfig {
        max_turns: 4,
        max_retries: 3,
        base_backoff: Duration::from_millis(500),
    };
    let out = run_agent(
        &provider,
        &EchoTool,
        vec![Message::User(
            "Call ping_orbit with label \"leo\" and reply with the echoed value.".into(),
        )],
        &cfg,
    )
    .await
    .expect("live tool loop failed");
    assert!(
        !out.executed_call_ids.is_empty(),
        "expected at least one tool call"
    );
    assert!(!out.text.is_empty(), "expected final text reply");
}

#[tokio::test]
#[ignore]
async fn live_anthropic() {
    run_live(ProviderKind::Anthropic, "ANTHROPIC").await;
}

#[tokio::test]
#[ignore]
async fn live_openai() {
    run_live(ProviderKind::OpenAi, "OPENAI").await;
}

#[tokio::test]
#[ignore]
async fn live_openrouter() {
    run_live(ProviderKind::OpenRouter, "OPENROUTER").await;
}

#[tokio::test]
#[ignore]
async fn live_deepseek() {
    run_live(ProviderKind::DeepSeek, "DEEPSEEK").await;
}

#[tokio::test]
#[ignore]
async fn live_gemini() {
    run_live(ProviderKind::Gemini, "GEMINI").await;
}
