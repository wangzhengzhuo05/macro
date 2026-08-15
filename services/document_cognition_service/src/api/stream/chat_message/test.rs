use super::*;

#[test]
fn send_chat_message_request_accepts_arbitrary_model_string() {
    let request: HttpSendChatMessageRequest = serde_json::from_value(serde_json::json!({
        "content": "hello",
        "model": "custom-provider/custom-model",
    }))
    .unwrap();

    assert_eq!(request.model, "custom-provider/custom-model");
    assert!(request.provider_api_key.is_none());
    assert!(request.openai_compatible.is_none());
}

#[test]
fn openai_compatible_configuration_is_trimmed_and_validated() {
    let request: HttpSendChatMessageRequest = serde_json::from_value(serde_json::json!({
        "content": "hello",
        "model": "customer/openai-compatible",
        "openai_compatible": {
            "base_url": " https://api.example.com/v1 ",
            "api_key": " key ",
            "model": " vendor/model "
        }
    }))
    .unwrap();
    let provider = validate_openai_compatible(request.openai_compatible.as_ref())
        .unwrap()
        .unwrap();
    assert_eq!(provider.base_url, "https://api.example.com/v1");
    assert_eq!(provider.api_key, "key");
    assert_eq!(provider.model, "vendor/model");
}

#[test]
fn openai_compatible_configuration_rejects_missing_fields() {
    let provider = HttpOpenAiCompatibleProvider {
        base_url: " ".to_string(),
        api_key: "key".to_string(),
        model: "model".to_string(),
    };
    assert!(validate_openai_compatible(Some(&provider)).is_err());
}

#[test]
fn customer_api_key_is_accepted() {
    let request: HttpSendChatMessageRequest = serde_json::from_value(serde_json::json!({
        "content": "hello",
        "model": "openai/gpt-5.6",
        "provider_api_key": "sk-customer",
    }))
    .unwrap();

    assert_eq!(request.provider_api_key.as_deref(), Some("sk-customer"));
}

#[test]
fn customer_api_key_validation_trims_and_rejects_oversized_values() {
    assert_eq!(
        validate_customer_api_key(Some("  sk-customer  ")).unwrap(),
        Some("sk-customer".to_string())
    );
    assert_eq!(validate_customer_api_key(Some("   ")).unwrap(), None);
    assert!(validate_customer_api_key(Some(&"x".repeat(MAX_CUSTOMER_API_KEY_LENGTH + 1))).is_err());
}

fn text(s: &str) -> AssistantMessagePart {
    AssistantMessagePart::Text { text: s.into() }
}
fn call(id: &str) -> AssistantMessagePart {
    AssistantMessagePart::ToolCall {
        name: "t".into(),
        json: serde_json::json!({}),
        id: id.into(),
    }
}
fn resp(id: &str) -> AssistantMessagePart {
    AssistantMessagePart::ToolCallResponseJson {
        name: "t".into(),
        json: serde_json::json!({}),
        id: id.into(),
    }
}
fn cancelled_err(id: &str) -> AssistantMessagePart {
    AssistantMessagePart::ToolCallErr {
        name: "t".into(),
        id: id.into(),
        description: "cancelled".to_string(),
    }
}

#[test]
fn noop_when_no_tool_calls() {
    let parts = vec![text("a"), text("b")];
    assert_eq!(resolve_pending_tool_calls(parts.clone()), parts);
}

#[test]
fn noop_when_all_tool_calls_resolved() {
    let parts = vec![text("a"), call("1"), resp("1"), text("b")];
    assert_eq!(resolve_pending_tool_calls(parts.clone()), parts);
}

#[test]
fn inserts_cancelled_err_after_trailing_unmatched_call() {
    let parts = vec![text("a"), call("1")];
    let out = resolve_pending_tool_calls(parts);
    assert_eq!(out, vec![text("a"), call("1"), cancelled_err("1")]);
}

#[test]
fn inserts_cancelled_err_immediately_after_unmatched_call() {
    let parts = vec![text("a"), call("1"), text("b")];
    let out = resolve_pending_tool_calls(parts);
    assert_eq!(
        out,
        vec![text("a"), call("1"), cancelled_err("1"), text("b")]
    );
}

#[test]
fn leaves_resolved_calls_alone_resolves_pending_ones() {
    let parts = vec![
        text("a"),
        call("1"),
        resp("1"),
        text("b"),
        call("2"),
        text("c"),
    ];
    let out = resolve_pending_tool_calls(parts);
    assert_eq!(
        out,
        vec![
            text("a"),
            call("1"),
            resp("1"),
            text("b"),
            call("2"),
            cancelled_err("2"),
            text("c"),
        ]
    );
}

#[test]
fn resolves_multiple_unmatched_calls() {
    let parts = vec![call("1"), text("x"), call("2")];
    let out = resolve_pending_tool_calls(parts);
    assert_eq!(
        out,
        vec![
            call("1"),
            cancelled_err("1"),
            text("x"),
            call("2"),
            cancelled_err("2"),
        ]
    );
}

#[test]
fn empty_input_stays_empty() {
    assert!(resolve_pending_tool_calls(vec![]).is_empty());
}
