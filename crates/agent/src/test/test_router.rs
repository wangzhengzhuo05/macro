use crate::AgentError;
use crate::model::PredefinedModel;
use crate::model::router::*;
use crate::model::types::Model;
use rig_core::providers::{anthropic, openai};

fn test_router() -> ModelRouter {
    let anthropic = anthropic::Client::builder()
        .api_key("test-anthropic-key")
        .build()
        .unwrap();
    let openai = openai::Client::builder()
        .api_key("test-openai-key")
        .build()
        .unwrap();
    let compatible = openai::CompletionsClient::builder()
        .api_key("test-compatible-key")
        .base_url("http://localhost:11434/v1")
        .build()
        .unwrap();

    ModelRouter::new(anthropic, openai).with_openai_client("local", compatible)
}

#[test]
fn openai_provider_routes_to_responses() {
    let router = test_router();

    assert!(matches!(
        router.route("openai/gpt-5.5").unwrap(),
        RoutedModel::OpenAiResponses(_)
    ));
}

#[test]
fn unroutable_ids_fall_back_to_the_smart_model() {
    let router = test_router();

    // Ids stored before dynamic model routing (bare api names, semantic tier
    // names) and ids naming an unregistered provider are all unroutable. Each
    // must fail to route, then fall back to the known Smart model — and the
    // fallback must put the *bare* api id on the wire: a provider-qualified
    // `anthropic/...` string 404s on the Anthropic API.
    let unroutable = [
        "claude-opus-4-6", // bare api id of a retired model
        "claude-opus-4-8", // bare api id of a current model
        "smart",           // semantic tier name
        "",                // empty
        "unregistered-provider/some-model",
    ];

    let smart = Model::from(PredefinedModel::Smart);
    for id in unroutable {
        assert!(router.route(id).is_err(), "`{id}` should not route");

        let RoutedModel::Anthropic(fallback) = router.route_or_default(id) else {
            panic!("`{id}` fallback should be native Anthropic");
        };
        let wire_id = fallback.completion().model;
        assert_eq!(
            wire_id,
            smart.name(),
            "`{id}` must fall back to the Smart model's bare api id, got `{wire_id}`"
        );
    }
}

#[test]
fn registered_openai_compatible_provider_routes_to_chat_completions() {
    let router = test_router();

    assert!(matches!(
        router.route("local/llama-3.3-70b").unwrap(),
        RoutedModel::OpenAiChatCompletions(_)
    ));
}

#[test]
fn customer_keys_only_replace_native_provider_clients() {
    let router = test_router()
        .with_customer_api_key("openai", "customer-key")
        .unwrap();
    assert!(matches!(
        router.route("openai/gpt-5.5").unwrap(),
        RoutedModel::OpenAiResponses(_)
    ));

    let result = test_router().with_customer_api_key("local", "customer-key");
    assert!(matches!(
        result,
        Err(AgentError::UnsupportedCustomerKeyProvider(provider)) if provider == "local"
    ));
}

#[tokio::test]
async fn customer_compatible_provider_routes_to_chat_completions() {
    let router = test_router()
        .with_customer_openai_compatible_provider("https://1.1.1.1/v1", "customer-key")
        .await
        .unwrap();
    assert!(matches!(
        router.route("customer/vendor/model-id").unwrap(),
        RoutedModel::OpenAiChatCompletions(_)
    ));
}

#[tokio::test]
async fn customer_compatible_provider_rejects_unsafe_endpoints() {
    for endpoint in [
        "http://api.example.com/v1",
        "https://127.0.0.1/v1",
        "https://10.0.0.1/v1",
        "https://[::1]/v1",
        "https://user:password@example.com/v1",
    ] {
        let result = test_router()
            .with_customer_openai_compatible_provider(endpoint, "customer-key")
            .await;
        assert!(result.is_err(), "{endpoint} should be rejected");
    }
}

#[test]
fn public_ip_filter_covers_private_and_documentation_ranges() {
    assert!(is_public_ipv4("1.1.1.1".parse().unwrap()));
    assert!(!is_public_ipv4("100.64.0.1".parse().unwrap()));
    assert!(!is_public_ipv4("198.51.100.1".parse().unwrap()));
    assert!(is_public_ipv6("2606:4700:4700::1111".parse().unwrap()));
    assert!(!is_public_ipv6("2001:db8::1".parse().unwrap()));
}
