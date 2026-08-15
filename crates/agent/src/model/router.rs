//! Model routing.
//!
//! Routing turns a `provider/model` api id into a runnable agent and owns the
//! provider fan-out so the rest of the crate stays provider-agnostic:
//!
//! - [`RoutedModel`] — the routed id bound to its provider client. One arm per
//!   wire protocol: Anthropic-native, OpenAI Responses, and OpenAI-compatible
//!   Chat Completions. Compatible providers live in a data registry keyed by
//!   name, so adding one is [`with_openai_provider`](ModelRouter::with_openai_provider).
//! - [`ProviderAgent`] — a built rig agent, with the same arms. Its
//!   [`run_stream`](ProviderAgent::run_stream) matches internally, so callers
//!   (e.g. `agent_loop`) hold one type and never fan out.
//!
//! Ids are addressed as `provider/model` (e.g. `anthropic/claude-opus-4-8`,
//! `groq/llama-3.3-70b`); routing picks the provider from the segment, never by
//! sniffing the id. Unroutable ids fall back to the default model.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use ai_toolset::{RequestContext, SearchableTool};
use ai_usage::{UsageContext, UsageRecorder};
use futures::StreamExt;
use macro_env_var::env_var;
use rig_agent::agent::{Agent, AgentBuilder, MultiTurnStreamItem};
use rig_agent::streaming::StreamingPrompt;
use rig_agent::tool::server::ToolServerHandle;
use rig_core::completion::{CompletionModel, GetTokenUsage};
use rig_core::message::Message;
use rig_core::providers::{anthropic, openai};
use rig_core::streaming::StreamedAssistantContent;

use super::PredefinedModel;
use super::anthropic::AnthropicModel;
use super::openai::{OpenAiChatCompletionsModel, OpenAiResponsesModel};
use super::types::Model;
use crate::error::AgentError;
use crate::hook::{RegisterFn, StreamBridge, ToolRouter};
use crate::stream::{ChatCompletionStream, StreamPart};

env_var! {
    struct ApiKeys {
        AnthropicApiKey,
        OpenaiApiKey,
        CerebrasApiKey
    }
}

/// Provider segment for native Anthropic.
const ANTHROPIC_PROVIDER: &str = "anthropic";
/// Provider segment the built-in OpenAI client is registered under.
const OPENAI_PROVIDER: &str = "openai";
/// Provider segment Cerebras is registered under (OpenAI-compatible Chat
/// Completions).
const CEREBRAS_PROVIDER: &str = "cerebras";
/// Cerebras inference endpoint (OpenAI-compatible Chat Completions API).
const CEREBRAS_BASE_URL: &str = "https://api.cerebras.ai/v1";
/// Request-scoped provider name used for arbitrary customer endpoints.
pub(crate) const CUSTOMER_OPENAI_COMPATIBLE_PROVIDER: &str = "customer";

/// A routed model id bound to the provider client that serves it.
pub(crate) enum RoutedModel<'a> {
    /// A model on Anthropic's native API.
    Anthropic(AnthropicModel<'a>),
    /// A model on the OpenAI-compatible Chat Completions API.
    OpenAiChatCompletions(OpenAiChatCompletionsModel<'a>),
    /// A model on OpenAI's Responses API.
    OpenAiResponses(OpenAiResponsesModel<'a>),
}

impl<'a> RoutedModel<'a> {
    /// Build the rig agent for this model, applying provider-specific thinking
    /// config. Pure construction — no model call is made here.
    pub(crate) fn into_agent(
        self,
        handle: ToolServerHandle,
        system_prompt: &str,
        max_turns: usize,
        max_tokens: u64,
    ) -> ProviderAgent {
        match self {
            RoutedModel::Anthropic(m) => {
                let thinking = m.thinking_params();
                ProviderAgent::Anthropic(build_agent(
                    m.completion(),
                    thinking,
                    handle,
                    system_prompt,
                    max_turns,
                    max_tokens,
                ))
            }
            RoutedModel::OpenAiChatCompletions(m) => {
                let thinking = m.thinking_params();
                ProviderAgent::OpenAiChatCompletions(build_agent(
                    m.completion(),
                    thinking,
                    handle,
                    system_prompt,
                    max_turns,
                    max_tokens,
                ))
            }
            RoutedModel::OpenAiResponses(m) => {
                let thinking = m.thinking_params();
                ProviderAgent::OpenAiResponses(build_agent(
                    m.completion(),
                    thinking,
                    handle,
                    system_prompt,
                    max_turns,
                    max_tokens,
                ))
            }
        }
    }
}

/// A built rig agent bound to the provider serving the session's model.
///
/// The two arms are different concrete `Agent<M>` types; [`run_stream`] hides
/// that behind one concrete [`ChatCompletionStream`], so callers never match.
///
/// [`run_stream`]: ProviderAgent::run_stream
pub(crate) enum ProviderAgent {
    /// An agent over Anthropic's native completion model.
    Anthropic(Agent<anthropic::completion::CompletionModel>),
    /// An agent over the OpenAI Chat Completions model.
    OpenAiChatCompletions(Agent<openai::completion::CompletionModel>),
    /// An agent over the OpenAI Responses model.
    OpenAiResponses(Agent<openai::responses_api::ResponsesCompletionModel>),
    /// A test-only agent over an arbitrary completion model (e.g. a scripted
    /// fake), type-erased so the enum itself stays non-generic.
    #[cfg(test)]
    Test(Box<dyn DynStreamAgent>),
}

impl ProviderAgent {
    /// Run the agentic loop and adapt rig's stream into the provider-agnostic
    /// [`StreamPart`] stream consumed by DCS. The provider fan-out is internal.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn run_stream(
        &self,
        prompt: Message,
        history: Vec<Message>,
        max_turns: usize,
        routing: ToolRouter,
        loaded_buffer: Arc<Mutex<Vec<SearchableTool>>>,
        register_loaded: RegisterFn,
        recorder: Arc<dyn UsageRecorder>,
        usage_ctx: UsageContext,
        model: String,
        request_context: RequestContext,
    ) -> ChatCompletionStream<'static> {
        match self {
            ProviderAgent::Anthropic(agent) => {
                drive_stream(
                    agent,
                    prompt,
                    history,
                    max_turns,
                    routing,
                    loaded_buffer,
                    register_loaded,
                    recorder,
                    usage_ctx,
                    model,
                    request_context.clone(),
                )
                .await
            }
            ProviderAgent::OpenAiChatCompletions(agent) => {
                drive_stream(
                    agent,
                    prompt,
                    history,
                    max_turns,
                    routing,
                    loaded_buffer,
                    register_loaded,
                    recorder,
                    usage_ctx,
                    model,
                    request_context.clone(),
                )
                .await
            }
            ProviderAgent::OpenAiResponses(agent) => {
                drive_stream(
                    agent,
                    prompt,
                    history,
                    max_turns,
                    routing,
                    loaded_buffer,
                    register_loaded,
                    recorder,
                    usage_ctx,
                    model,
                    request_context.clone(),
                )
                .await
            }
            #[cfg(test)]
            ProviderAgent::Test(agent) => {
                agent
                    .run_stream_dyn(
                        prompt,
                        history,
                        max_turns,
                        routing,
                        loaded_buffer,
                        register_loaded,
                        recorder,
                        usage_ctx,
                        model,
                        request_context.clone(),
                    )
                    .await
            }
        }
    }
}

/// Routes model api-id strings to the provider client that serves them.
///
/// Holds native Anthropic and OpenAI Responses clients plus a registry of
/// OpenAI-compatible Chat Completions clients keyed by provider name. The
/// built-in [`OPENAI_PROVIDER`] always uses Responses; register compatible
/// providers with [`with_openai_provider`](Self::with_openai_provider).
#[derive(Clone)]
pub struct ModelRouter {
    anthropic: Arc<anthropic::Client>,
    openai: Arc<openai::Client>,
    openai_compatible: HashMap<String, Arc<openai::CompletionsClient>>,
}

impl ModelRouter {
    /// Build a router over native Anthropic and OpenAI Responses clients, with
    /// no OpenAI-compatible Chat Completions providers registered yet.
    pub fn new(anthropic: anthropic::Client, openai: openai::Client) -> Self {
        Self {
            anthropic: Arc::new(anthropic),
            openai: Arc::new(openai),
            openai_compatible: HashMap::new(),
        }
    }

    /// Build a router with the built-in providers from the environment.
    ///
    /// Requires `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, and `CEREBRAS_API_KEY`.
    /// Chain [`with_openai_provider`](Self::with_openai_provider) to add more.
    pub fn try_from_env() -> Result<Self, AgentError> {
        let env = ApiKeys::new()?;
        let anthropic = anthropic::Client::builder()
            .api_key(env.anthropic_api_key.to_string())
            .build()?;
        // Default base URL is api.openai.com; OpenAI's GPT models use
        // Responses API so reasoning models get max_output_tokens.
        let openai = openai::Client::builder()
            .api_key(env.openai_api_key.to_string())
            .build()?;
        // Cerebras speaks the OpenAI Chat Completions API, so it rides the
        // compatible-provider registry: `cerebras/<model>` ids route to it.
        Self::new(anthropic, openai).with_openai_provider(
            CEREBRAS_PROVIDER,
            CEREBRAS_BASE_URL,
            &env.cerebras_api_key,
        )
    }

    /// The process-wide full router, built from the environment on first use.
    ///
    /// This is the only router the crate uses — every entry point routes through
    /// the same fully-populated instance, so a model id resolves identically
    /// everywhere. Register additional OpenAI-compatible providers here as they
    /// are added.
    pub(crate) fn shared() -> Result<&'static ModelRouter, AgentError> {
        static ROUTER: OnceLock<ModelRouter> = OnceLock::new();
        if let Some(router) = ROUTER.get() {
            return Ok(router);
        }
        let router = Self::try_from_env()?;
        Ok(ROUTER.get_or_init(|| router))
    }

    /// Register an already-built OpenAI-compatible Chat Completions client under
    /// `provider`.
    pub fn with_openai_client(
        mut self,
        provider: impl Into<String>,
        client: openai::CompletionsClient,
    ) -> Self {
        self.openai_compatible
            .insert(provider.into(), Arc::new(client));
        self
    }

    /// Register an OpenAI-compatible Chat Completions provider from a base URL
    /// and key.
    ///
    /// This is the whole cost of adding a provider — models served by it are
    /// then reachable as `provider/<model-id>`. The extension point for the
    /// open provider set (Cerebras is wired this way in [`try_from_env`]).
    ///
    /// [`try_from_env`]: Self::try_from_env
    pub fn with_openai_provider(
        self,
        provider: impl Into<String>,
        base_url: &str,
        api_key: &str,
    ) -> Result<Self, AgentError> {
        let client = openai::CompletionsClient::builder()
            .api_key(api_key)
            .base_url(base_url)
            .build()?;
        Ok(self.with_openai_client(provider, client))
    }

    /// Register a request-scoped, customer-funded OpenAI Chat Completions
    /// endpoint after applying outbound-network safety checks.
    ///
    /// Only public HTTPS endpoints are accepted. DNS results are validated and
    /// pinned into a no-proxy, no-redirect client so a compatible endpoint
    /// cannot redirect or rebind a request into Macro's private network.
    pub async fn with_customer_openai_compatible_provider(
        self,
        base_url: &str,
        api_key: &str,
    ) -> Result<Self, AgentError> {
        let endpoint = CustomerProviderEndpoint::resolve(base_url).await?;
        let mut http = reqwest::Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10));
        if let Some((host, addresses)) = endpoint.dns_override {
            http = http.resolve_to_addrs(&host, &addresses);
        }
        let http = http
            .build()
            .map_err(|_| AgentError::CustomerProviderHttpClient)?;
        let client = openai::CompletionsClient::builder()
            .http_client(http)
            .api_key(api_key)
            .base_url(endpoint.base_url)
            .build()?;
        Ok(self.with_openai_client(CUSTOMER_OPENAI_COMPATIBLE_PROVIDER, client))
    }

    /// Replace a built-in provider client with one authenticated by a
    /// customer-supplied API key.
    ///
    /// Only native Anthropic and OpenAI are accepted. The returned router is
    /// request-scoped and must not be installed as the process-wide router.
    pub fn with_customer_api_key(
        mut self,
        provider: &str,
        api_key: &str,
    ) -> Result<Self, AgentError> {
        match provider {
            ANTHROPIC_PROVIDER => {
                self.anthropic = Arc::new(
                    anthropic::Client::builder()
                        .api_key(api_key.to_string())
                        .build()?,
                );
            }
            OPENAI_PROVIDER => {
                self.openai = Arc::new(
                    openai::Client::builder()
                        .api_key(api_key.to_string())
                        .build()?,
                );
            }
            _ => {
                return Err(AgentError::UnsupportedCustomerKeyProvider(
                    provider.to_string(),
                ));
            }
        }
        Ok(self)
    }

    /// Route + build the agent in one step, falling back to the default model on
    /// an unroutable id.
    pub(crate) fn agent(
        &self,
        model: &str,
        handle: ToolServerHandle,
        system_prompt: &str,
        max_turns: usize,
        max_tokens: u64,
    ) -> ProviderAgent {
        self.route_or_default(model)
            .into_agent(handle, system_prompt, max_turns, max_tokens)
    }

    /// Route + build an agent without falling back to a server-funded model.
    ///
    /// Customer-key requests use this path so an invalid model can never
    /// silently consume the service's default provider credentials.
    pub(crate) fn customer_agent(
        &self,
        model: &str,
        handle: ToolServerHandle,
        system_prompt: &str,
        max_turns: usize,
        max_tokens: u64,
    ) -> ProviderAgent {
        self.route(model)
            .expect("customer API key provider was validated before session creation")
            .into_agent(handle, system_prompt, max_turns, max_tokens)
    }

    /// Route a `provider/model` id to the provider that serves it.
    ///
    /// Returns [`AgentError::UnknownModel`] if no provider claims it (and
    /// [`AgentError::MalformedModel`] if the id has no `provider/` segment).
    pub(crate) fn route<'a>(&self, model: &'a str) -> Result<RoutedModel<'a>, AgentError> {
        let parsed = Model::try_from(model)?;

        if parsed.provider() == ANTHROPIC_PROVIDER {
            return Ok(RoutedModel::Anthropic(AnthropicModel::new(
                parsed,
                self.anthropic.clone(),
            )));
        }
        if parsed.provider() == OPENAI_PROVIDER {
            return Ok(RoutedModel::OpenAiResponses(OpenAiResponsesModel::new(
                parsed,
                self.openai.clone(),
            )));
        }
        if let Some(client) = self.openai_compatible.get(parsed.provider()) {
            let client = Arc::clone(client);
            if parsed.provider() == CUSTOMER_OPENAI_COMPATIBLE_PROVIDER {
                return Ok(RoutedModel::OpenAiChatCompletions(
                    OpenAiChatCompletionsModel::new_customer_compatible(parsed, client),
                ));
            }
            return Ok(RoutedModel::OpenAiChatCompletions(
                OpenAiChatCompletionsModel::new(parsed, client),
            ));
        }
        Err(AgentError::UnknownModel(model.to_string()))
    }

    /// Route `model`, falling back to the default model on an unroutable id.
    pub(crate) fn route_or_default<'a>(&self, model: &'a str) -> RoutedModel<'a> {
        self.route(model).unwrap_or_else(|_| self.default_model())
    }

    /// The fallback model: native Anthropic serving [`PredefinedModel::Smart`].
    ///
    /// Built via `From<PredefinedModel>` so the bound [`Model`] carries the
    /// bare api id — `PredefinedModel`'s `Display` is the provider-qualified
    /// routing id, which the Anthropic API rejects as a model name.
    fn default_model(&self) -> RoutedModel<'static> {
        RoutedModel::Anthropic(AnthropicModel::new(
            PredefinedModel::Smart.into(),
            self.anthropic.clone(),
        ))
    }
}

struct CustomerProviderEndpoint {
    base_url: String,
    dns_override: Option<(String, Vec<SocketAddr>)>,
}

impl CustomerProviderEndpoint {
    async fn resolve(raw: &str) -> Result<Self, AgentError> {
        let mut url = url::Url::parse(raw).map_err(|_| {
            AgentError::InvalidCustomerProviderEndpoint("malformed URL".to_string())
        })?;
        if url.scheme() != "https" {
            return Err(AgentError::InvalidCustomerProviderEndpoint(
                "HTTPS is required".to_string(),
            ));
        }
        if !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(AgentError::InvalidCustomerProviderEndpoint(
                "credentials, query strings, and fragments are not allowed".to_string(),
            ));
        }
        let host = url.host_str().ok_or_else(|| {
            AgentError::InvalidCustomerProviderEndpoint("host is required".to_string())
        })?;
        let port = url.port_or_known_default().ok_or_else(|| {
            AgentError::InvalidCustomerProviderEndpoint("port is required".to_string())
        })?;

        let dns_override = match host.parse::<IpAddr>() {
            Ok(ip) => {
                ensure_public_ip(ip)?;
                None
            }
            Err(_) => {
                let resolved = tokio::time::timeout(
                    Duration::from_secs(5),
                    tokio::net::lookup_host((host, port)),
                )
                .await
                .map_err(|_| AgentError::CustomerProviderEndpointResolution)?
                .map_err(|_| AgentError::CustomerProviderEndpointResolution)?;
                let addresses = resolved.collect::<Vec<_>>();
                if addresses.is_empty() {
                    return Err(AgentError::CustomerProviderEndpointResolution);
                }
                for address in &addresses {
                    ensure_public_ip(address.ip())?;
                }
                Some((host.to_string(), addresses))
            }
        };

        // Rig appends the Chat Completions path to this base URL. Normalizing
        // the trailing slash avoids a double slash on permissive providers.
        let normalized_path = url.path().trim_end_matches('/').to_string();
        url.set_path(if normalized_path.is_empty() {
            "/"
        } else {
            &normalized_path
        });
        Ok(Self {
            base_url: url.as_str().trim_end_matches('/').to_string(),
            dns_override,
        })
    }
}

fn ensure_public_ip(ip: IpAddr) -> Result<(), AgentError> {
    let public = match ip {
        IpAddr::V4(ip) => is_public_ipv4(ip),
        IpAddr::V6(ip) => is_public_ipv6(ip),
    };
    if public {
        Ok(())
    } else {
        Err(AgentError::InvalidCustomerProviderEndpoint(
            "host must resolve only to public IP addresses".to_string(),
        ))
    }
}

/// Whether an IPv4 address is safe for a customer-configured outbound target.
pub(crate) fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(a == 0
        || a == 10
        || a == 127
        || (a == 100 && (64..=127).contains(&b))
        || (a == 169 && b == 254)
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 192 && b == 0 && c == 2)
        || (a == 192 && b == 88 && c == 99)
        || (a == 192 && b == 168)
        || (a == 198 && (b == 18 || b == 19))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113)
        || (224..=239).contains(&a)
        || a >= 240)
}

/// Whether an IPv6 address is safe for a customer-configured outbound target.
pub(crate) fn is_public_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_public_ipv4(mapped);
    }
    let segments = ip.segments();
    let in_global_unicast = (segments[0] & 0xe000) == 0x2000;
    let documentation = segments[0] == 0x2001 && segments[1] == 0x0db8;
    let protocol_assignments = segments[0] == 0x2001 && segments[1] <= 0x01ff;
    let documentation_v2 = segments[0] == 0x3fff && (segments[1] & 0xf000) == 0;
    in_global_unicast && !documentation && !protocol_assignments && !documentation_v2
}

/// Build a rig agent from a completion model and per-session config.
fn build_agent<M: CompletionModel>(
    model: M,
    thinking: Option<serde_json::Value>,
    handle: ToolServerHandle,
    system_prompt: &str,
    max_turns: usize,
    max_tokens: u64,
) -> Agent<M> {
    let mut builder = AgentBuilder::new(model)
        .tool_server_handle(handle)
        .default_max_turns(max_turns)
        .max_tokens(max_tokens)
        .preamble(system_prompt);
    if let Some(params) = thinking {
        builder = builder.additional_params(params);
    }
    builder.build()
}

/// Run the agentic loop on `agent` and adapt rig's stream into the
/// provider-agnostic [`StreamPart`] stream consumed by DCS.
#[allow(clippy::too_many_arguments)]
async fn drive_stream<M>(
    agent: &Agent<M>,
    prompt: Message,
    history: Vec<Message>,
    max_turns: usize,
    routing: ToolRouter,
    loaded_buffer: Arc<Mutex<Vec<SearchableTool>>>,
    register_loaded: RegisterFn,
    recorder: Arc<dyn UsageRecorder>,
    usage_ctx: UsageContext,
    model: String,
    request_context: RequestContext,
) -> ChatCompletionStream<'static>
where
    M: CompletionModel + 'static,
    M::StreamingResponse: GetTokenUsage + Send + Sync,
{
    let (bridge, mut rx) = StreamBridge::channel(
        routing,
        loaded_buffer,
        register_loaded,
        request_context.searchable_tools.clone(),
        request_context.cancel.clone(),
    );
    // Driver-side sender for parts derived from rig stream items (thinking,
    // usage, errors). The lifecycle hooks (text, tool call, tool response) send
    // through their own clone inside `bridge`; both feed the same FIFO channel.
    let driver_tx = bridge.sender();

    let mut rig_stream = agent
        .stream_prompt(prompt)
        .history(history)
        .max_turns(max_turns)
        .max_invalid_tool_call_retries(crate::hook::MAX_INVALID_TOOL_CALL_RETRIES)
        .add_hook(bridge)
        .await;

    // Drive the rig stream on its own task. The hook emits a tool call the
    // moment the model finishes it — *before* the (often slow) tool executes —
    // but rig runs that execution inside a single `rig_stream.next()` poll, so
    // draining the channel only between polls would hold the pending tool call
    // hidden until its response landed. Polling the rig stream here, off the
    // consumer's path, lets every hook-emitted part flow through `rx` and out
    // to the client as soon as it is produced — so a tool call renders in its
    // pending state immediately and its response renders when execution
    // finishes.
    let driver = tokio::spawn(async move {
        let mut thinking_buf = String::new();

        while let Some(item) = rig_stream.next().await {
            match item {
                Ok(MultiTurnStreamItem::StreamAssistantItem(
                    StreamedAssistantContent::ReasoningDelta { reasoning, .. },
                )) => {
                    thinking_buf.push_str(&reasoning);
                }
                other => {
                    if !thinking_buf.is_empty() {
                        let _ = driver_tx
                            .send(Ok(StreamPart::Thinking(std::mem::take(&mut thinking_buf))));
                    }
                    match other {
                        Ok(MultiTurnStreamItem::FinalResponse(final_resp)) => {
                            let usage = final_resp.usage;
                            // Best-effort cost logging; never fails the stream.
                            recorder.record(usage_ctx.clone().into_event(
                                model.clone(),
                                usage.input_tokens,
                                usage.output_tokens,
                            ));
                            let _ = driver_tx.send(Ok(StreamPart::Usage(crate::stream::Usage {
                                input_tokens: usage.input_tokens,
                                output_tokens: usage.output_tokens,
                            })));
                        }
                        Err(e) => {
                            let _ = driver_tx.send(Err(AgentError::Streaming(e)));
                        }
                        _ => {}
                    }
                }
            }
        }
        if !thinking_buf.is_empty() {
            let _ = driver_tx.send(Ok(StreamPart::Thinking(std::mem::take(&mut thinking_buf))));
        }
        // Dropping `rig_stream` (and with it the hook's sender) plus `driver_tx`
        // here closes the channel, ending the consumer stream below.
    });

    // Abort the driver when the consumer drops the returned stream (e.g. on
    // cancellation), which drops `rig_stream` and cancels any in-flight tool —
    // matching the prior behaviour where the rig stream lived inline.
    struct AbortOnDrop(tokio::task::JoinHandle<()>);
    impl Drop for AbortOnDrop {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let guard = AbortOnDrop(driver);

    let stream = async_stream::stream! {
        let _guard = guard;
        while let Some(part) = rx.recv().await {
            yield part;
        }
    };

    Box::pin(stream)
}

/// Test-only type erasure so [`ProviderAgent`] can hold an arbitrary
/// [`Agent<M>`] (e.g. a scripted fake model) without the enum becoming generic.
/// Mirrors the production arms: it just drives [`drive_stream`].
#[cfg(test)]
pub(crate) trait DynStreamAgent: Send + Sync {
    #[allow(clippy::too_many_arguments)]
    fn run_stream_dyn<'a>(
        &'a self,
        prompt: Message,
        history: Vec<Message>,
        max_turns: usize,
        routing: ToolRouter,
        loaded_buffer: Arc<Mutex<Vec<SearchableTool>>>,
        register_loaded: RegisterFn,
        recorder: Arc<dyn UsageRecorder>,
        usage_ctx: UsageContext,
        model: String,
        request_context: RequestContext,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = ChatCompletionStream<'static>> + Send + 'a>,
    >;
}

#[cfg(test)]
impl<M> DynStreamAgent for Agent<M>
where
    M: CompletionModel + 'static,
    M::StreamingResponse: GetTokenUsage + Send + Sync,
{
    fn run_stream_dyn<'a>(
        &'a self,
        prompt: Message,
        history: Vec<Message>,
        max_turns: usize,
        routing: ToolRouter,
        loaded_buffer: Arc<Mutex<Vec<SearchableTool>>>,
        register_loaded: RegisterFn,
        recorder: Arc<dyn UsageRecorder>,
        usage_ctx: UsageContext,
        model: String,
        request_context: RequestContext,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = ChatCompletionStream<'static>> + Send + 'a>,
    > {
        Box::pin(drive_stream(
            self,
            prompt,
            history,
            max_turns,
            routing,
            loaded_buffer,
            register_loaded,
            recorder,
            usage_ctx,
            model,
            request_context,
        ))
    }
}

#[cfg(test)]
impl ProviderAgent {
    /// Build a test-only [`ProviderAgent`] backed by `model` (a fake completion
    /// model), wired through the same [`build_agent`] used in production.
    pub(crate) fn test<M>(
        model: M,
        system_prompt: &str,
        max_turns: usize,
        max_tokens: u64,
        handle: ToolServerHandle,
    ) -> Self
    where
        M: CompletionModel + 'static,
        M::StreamingResponse: GetTokenUsage + Send + Sync,
    {
        ProviderAgent::Test(Box::new(build_agent(
            model,
            None,
            handle,
            system_prompt,
            max_turns,
            max_tokens,
        )))
    }
}
