//! Typed `herdr.llmComplete(params, opts?)` host op.
//!
//! Keys stay host-side: config (`~/.config/herdr-cm/config.toml`,
//! path supplied by the host, never by the mod) names providers
//! with `api_key_env` references only; the key value is read
//! from the host environment at call time and never enters mod
//! JS, results, or error messages. No generic fetch/exec: the
//! mod picks a configured provider/model (allowlist enforced),
//! the host builds one fixed chat-completion request
//! (OpenAI-compatible or Anthropic Messages; `mock` only when
//! explicitly configured, for tests/local dev) and returns
//! structured text/value + usage + cost (when pricing is
//! configured). Tool-less by construction: message roles are
//! system/user/assistant only. Non-streaming in this slice;
//! streaming/abort granularity is #222 (timeout + cooperative
//! script cancel discarding the result is what exists today).
//!
//! Budgets are host-enforced process-wide counters (the host
//! cannot see job boundaries): calls, cumulative tokens,
//! cumulative known cost, and concurrency, from `[budgets]`.
//! Per-job call budgets additionally live in herdr-cm core.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct LlmContext {
    /// herdr-cm config path, host-derived.
    pub config_path: PathBuf,
    /// Live only, like herdr.hc: demo rejects clearly.
    pub live: bool,
}

#[derive(Debug, Clone, Default)]
struct Provider {
    kind: String, // openai | anthropic | mock
    base_url: Option<String>,
    api_key_env: Option<String>,
    token_file: Option<String>,
    max_classification: Option<String>,
    input_cost_per_mtok: Option<f64>,
    output_cost_per_mtok: Option<f64>,
}

#[derive(Debug, Clone)]
struct Config {
    providers: BTreeMap<String, Provider>,
    fast: Option<String>,
    orchestrator: Option<String>,
    brain: Option<String>,
    expert: Option<String>,
    vision: Option<String>,
    allow: Vec<String>,
    max_calls: u64,
    max_tokens: u64,
    max_cost_usd: Option<f64>,
    max_concurrent: usize,
    max_output_tokens: u64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            providers: BTreeMap::new(),
            fast: None,
            orchestrator: None,
            brain: None,
            expert: None,
            vision: None,
            allow: Vec::new(),
            max_calls: 200,
            max_tokens: 2_000_000,
            max_cost_usd: None,
            max_concurrent: 4,
            max_output_tokens: 8192,
        }
    }
}

static CALLS: AtomicU64 = AtomicU64::new(0);
static TOKENS: AtomicU64 = AtomicU64::new(0);
static COST_MICROS: AtomicU64 = AtomicU64::new(0);
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

struct InFlight;
impl Drop for InFlight {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Minimal TOML subset parser for the herdr-cm schema:
/// `[section]` / `[providers.name]`, string/number/bool and
/// string-array values. Unknown keys are ignored here (the
/// mod panel reports them); malformed lines are an error so a
/// broken config never silently becomes defaults.
fn parse_config(text: &str) -> Result<Config, String> {
    let mut cfg = Config::default();
    let mut section = String::new();
    for (i, raw) in text.lines().enumerate() {
        let line = strip_comment(raw).trim().to_string();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("herdr.llmComplete: config line {} malformed", i + 1))?;
        let key = key.trim();
        let value = value.trim();
        let full = if section.is_empty() {
            key.to_string()
        } else {
            format!("{section}.{key}")
        };
        let s = parse_string(value);
        let n = value.parse::<f64>().ok();
        if let Some(rest) = full.strip_prefix("providers.") {
            if let Some((name, field)) = rest.split_once('.') {
                let p = cfg.providers.entry(name.to_string()).or_default();
                match field {
                    "kind" => p.kind = s.unwrap_or_default(),
                    "base_url" => p.base_url = s,
                    "api_key_env" => p.api_key_env = s,
                    "token_file" => p.token_file = s,
                    "max_classification" => p.max_classification = s,
                    "input_cost_per_mtok" => p.input_cost_per_mtok = n,
                    "output_cost_per_mtok" => p.output_cost_per_mtok = n,
                    _ => {}
                }
                continue;
            }
        }
        match full.as_str() {
            "models.fast" => cfg.fast = s.filter(|v| !v.is_empty()),
            "models.orchestrator" => {
                cfg.orchestrator = s.filter(|v| !v.is_empty())
            }
            "models.brain" => cfg.brain = s.filter(|v| !v.is_empty()),
            "models.expert" => cfg.expert = s.filter(|v| !v.is_empty()),
            "models.vision" => cfg.vision = s.filter(|v| !v.is_empty()),
            "models.allow" => cfg.allow = parse_string_array(value),
            "budgets.max_llm_calls_per_job" => {
                // Per-job in core; host ceiling is 10x so one
                // job cannot starve the process budget logic.
                if let Some(v) = n {
                    cfg.max_calls = ((v as u64).saturating_mul(10)).max(1);
                }
            }
            "budgets.max_llm_calls" => {
                if let Some(v) = n {
                    cfg.max_calls = (v as u64).max(1);
                }
            }
            "budgets.max_input_tokens" | "budgets.max_tokens" => {
                if let Some(v) = n {
                    cfg.max_tokens = (v as u64).max(1);
                }
            }
            "budgets.max_cost_usd_per_job" | "budgets.max_cost_usd" => {
                cfg.max_cost_usd = n;
            }
            "budgets.max_concurrent_llm" => {
                if let Some(v) = n {
                    cfg.max_concurrent = (v as usize).clamp(1, 16);
                }
            }
            "budgets.max_output_tokens" => {
                if let Some(v) = n {
                    cfg.max_output_tokens = (v as u64).clamp(1, 65536);
                }
            }
            _ => {}
        }
    }
    for (name, p) in cfg.providers.iter_mut() {
        if p.kind.is_empty() {
            p.kind = if name == "anthropic" {
                "anthropic".into()
            } else {
                "openai".into()
            };
        }
    }
    Ok(cfg)
}

fn strip_comment(line: &str) -> &str {
    let mut in_str = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_str = !in_str,
            '#' if !in_str => return &line[..i],
            _ => {}
        }
    }
    line
}

fn parse_string(v: &str) -> Option<String> {
    let v = v.trim();
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        Some(v[1..v.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\"))
    } else {
        None
    }
}

fn parse_string_array(v: &str) -> Vec<String> {
    let v = v.trim();
    if !(v.starts_with('[') && v.ends_with(']')) {
        return Vec::new();
    }
    v[1..v.len() - 1]
        .split(',')
        .filter_map(|part| parse_string(part.trim()))
        .collect()
}

#[derive(Debug, Clone)]
struct Request {
    provider: String,
    model: String,
    system: Option<String>,
    messages: Vec<(String, String)>,
    schema: Option<Value>,
    max_tokens: u64,
    temperature: Option<f64>,
    timeout: Duration,
    role: Option<String>,
    classification: Option<String>,
    fallbacks: Vec<String>,
}

fn parse_request(params_json: &str, cfg: &Config) -> Result<Request, String> {
    let v: Value = serde_json::from_str(params_json)
        .map_err(|e| format!("herdr.llmComplete: bad params: {e}"))?;
    let obj = v
        .get("params")
        .and_then(|p| p.as_object())
        .ok_or("herdr.llmComplete: params must be an object")?;
    let allowed = [
        "model", "provider", "system", "prompt", "input", "messages",
        "schema", "maxTokens", "temperature", "role", "classification",
    ];
    for key in obj.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!(
                "herdr.llmComplete: unknown param {key:?} rejected (allowed: {})",
                allowed.join(", ")
            ));
        }
    }
    let timeout_ms = v
        .get("timeout_ms")
        .and_then(|t| t.as_u64())
        .map(|t| t.clamp(1_000, 300_000))
        .unwrap_or(120_000);
    // Model resolution: explicit provider/model, else
    // provider + model, else models.fast / orchestrator.
    // Router-first (refs #846 slice 3): caller asks by
    // role; host routing config maps role -> provider/model
    // list (comma = fallback order). No hardcoded route.
    let role = obj.get("role").and_then(|r| r.as_str()).map(str::to_string);
    if let Some(r) = &role {
        if !["fast", "brain", "expert", "vision"].contains(&r.as_str()) {
            return Err(format!(
                "herdr.llmComplete: unknown role {r:?} (fast|brain|expert|vision)"
            ));
        }
    }
    let classification = obj
        .get("classification")
        .and_then(|c| c.as_str())
        .map(str::to_string);
    let routed = match role.as_deref() {
        Some("brain") => cfg.brain.clone().or_else(|| cfg.orchestrator.clone()),
        Some("expert") => cfg.expert.clone(),
        Some("vision") => cfg.vision.clone(),
        Some(_) => cfg.fast.clone(),
        None => None,
    };
    let model_list = obj
        .get("model")
        .and_then(|m| m.as_str())
        .map(str::to_string)
        .or(routed)
        .or_else(|| cfg.fast.clone())
        .or_else(|| cfg.orchestrator.clone())
        .ok_or_else(|| match &role {
            Some(r) => format!(
                "herdr.llmComplete: no route for role {r:?} — set models.{r} \
                 in the local private routing config (named no-route)"
            ),
            None => "herdr.llmComplete: no model — set models.fast in \
             ~/.config/herdr-cm/config.toml or pass params.model"
                .to_string(),
        })?;
    let mut route_parts = model_list.split(',').map(|p| p.trim().to_string());
    let model_raw = route_parts.next().unwrap_or_default();
    let fallbacks: Vec<String> = route_parts.filter(|p| !p.is_empty()).collect();
    let (provider, model) =
        match (obj.get("provider").and_then(|p| p.as_str()), model_raw.split_once('/')) {
            (Some(p), _) => (p.to_string(), model_raw.clone()),
            (None, Some((p, m))) => (p.to_string(), m.to_string()),
            (None, None) => {
                return Err(format!(
                    "herdr.llmComplete: model {model_raw:?} must be provider/model"
                ))
            }
        };
    if provider.is_empty()
        || model.is_empty()
        || provider.len() > 64
        || model.len() > 128
        || !provider
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
    {
        return Err("herdr.llmComplete: bad provider/model".into());
    }
    let prov = cfg.providers.get(&provider).ok_or_else(|| {
        format!(
            "herdr.llmComplete: provider {provider:?} is not configured \
             (add [providers.{provider}] to ~/.config/herdr-cm/config.toml)"
        )
    })?;
    if !["openai", "anthropic", "mock"].contains(&prov.kind.as_str()) {
        return Err(format!(
            "herdr.llmComplete: provider {provider:?} kind {:?} not supported (openai|anthropic|mock)",
            prov.kind
        ));
    }
    // Classification ceiling: provider may declare the
    // highest classification it may receive; above it is a
    // named refusal, never a silent downgrade.
    if let (Some(want), Some(ceiling)) = (&classification, &prov.max_classification) {
        let rank = |c: &str| match c {
            "public" => 0,
            "internal" => 1,
            "confidential" => 2,
            "secret" => 3,
            _ => 99,
        };
        if rank(want) > rank(ceiling) {
            return Err(format!(
                "herdr.llmComplete: classification {want:?} exceeds provider {:?} ceiling {ceiling:?} (named refusal)",
                provider
            ));
        }
    }
    // Allowlist: models.allow patterns provider/* or
    // provider/model; empty = any configured provider.
    if !cfg.allow.is_empty() {
        let full = format!("{provider}/{model}");
        let ok = cfg.allow.iter().any(|pat| {
            pat == &full
                || pat.strip_suffix("/*").is_some_and(|p| p == provider)
        });
        if !ok {
            return Err(format!(
                "herdr.llmComplete: model {full:?} is not in models.allow"
            ));
        }
    }
    let text_field = |name: &str, cap: usize| -> Result<Option<String>, String> {
        match obj.get(name) {
            None => Ok(None),
            Some(v) => v
                .as_str()
                .filter(|s| s.len() <= cap)
                .map(|s| Some(s.to_string()))
                .ok_or_else(|| {
                    format!("herdr.llmComplete: params.{name} must be a string up to {cap} chars")
                }),
        }
    };
    let system = text_field("system", 32_768)?;
    let mut messages: Vec<(String, String)> = Vec::new();
    if let Some(msgs) = obj.get("messages") {
        let arr = msgs
            .as_array()
            .ok_or("herdr.llmComplete: params.messages must be an array")?;
        if arr.len() > 64 {
            return Err("herdr.llmComplete: params.messages over 64 entries".into());
        }
        for m in arr {
            let role = m.get("role").and_then(|r| r.as_str()).unwrap_or("");
            if !["system", "user", "assistant"].contains(&role) {
                return Err(format!(
                    "herdr.llmComplete: message role {role:?} rejected (tool-less: system|user|assistant)"
                ));
            }
            let content = m
                .get("content")
                .and_then(|c| c.as_str())
                .filter(|s| s.len() <= 131_072)
                .ok_or("herdr.llmComplete: message content must be a string up to 131072 chars")?;
            messages.push((role.to_string(), content.to_string()));
        }
    }
    let prompt = text_field("prompt", 131_072)?;
    let input = text_field("input", 131_072)?;
    if messages.is_empty() {
        let mut user = prompt.unwrap_or_default();
        if let Some(inp) = input {
            if !user.is_empty() {
                user.push_str("\n\n");
            }
            user.push_str(&inp);
        }
        if user.is_empty() {
            return Err(
                "herdr.llmComplete: params.prompt/input or params.messages is required"
                    .into(),
            );
        }
        messages.push(("user".into(), user));
    }
    let schema = match obj.get("schema") {
        None => None,
        Some(s) if s.is_object() && s.to_string().len() <= 16_384 => {
            Some(s.clone())
        }
        Some(_) => {
            return Err(
                "herdr.llmComplete: params.schema must be a JSON-schema object up to 16 KiB"
                    .into(),
            )
        }
    };
    let max_tokens = obj
        .get("maxTokens")
        .and_then(|t| t.as_u64())
        .unwrap_or(2048)
        .clamp(1, cfg.max_output_tokens);
    let temperature = match obj.get("temperature") {
        None => None,
        Some(t) => t
            .as_f64()
            .filter(|x| (0.0..=2.0).contains(x))
            .map(Some)
            .ok_or("herdr.llmComplete: params.temperature must be 0..=2")?,
    };
    Ok(Request {
        provider,
        model,
        system,
        messages,
        schema,
        max_tokens,
        temperature,
        timeout: Duration::from_millis(timeout_ms),
        role,
        classification,
        fallbacks,
    })
}

fn validate_base_url(url: &str) -> Result<String, String> {
    let url = url.trim_end_matches('/');
    if url.contains('@') || url.contains('?') || url.contains('#') {
        return Err("herdr.llmComplete: provider base_url must not contain userinfo/query/fragment".into());
    }
    if let Some(rest) = url.strip_prefix("https://") {
        if rest.is_empty() || rest.contains(char::is_whitespace) {
            return Err("herdr.llmComplete: bad provider base_url".into());
        }
        return Ok(url.to_string());
    }
    if let Some(rest) = url.strip_prefix("http://") {
        let host = rest
            .split('/')
            .next()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("");
        if ["localhost", "127.0.0.1", "[::1]"].contains(&host) {
            return Ok(url.to_string());
        }
        return Err(
            "herdr.llmComplete: http base_url is localhost-only (use https for remote providers)"
                .into(),
        );
    }
    Err("herdr.llmComplete: provider base_url must be https:// (or http://localhost)".into())
}

fn system_with_schema(req: &Request) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(s) = &req.system {
        parts.push(s.clone());
    }
    if let Some(schema) = &req.schema {
        parts.push(format!(
            "Reply with a single JSON value matching this JSON schema, no prose, no code fence:\n{schema}"
        ));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n\n"))
    }
}

fn openai_payload(req: &Request) -> Value {
    let mut msgs: Vec<Value> = Vec::new();
    if let Some(sys) = system_with_schema(req) {
        msgs.push(json!({"role": "system", "content": sys}));
    }
    for (role, content) in &req.messages {
        msgs.push(json!({"role": role, "content": content}));
    }
    let mut body = json!({
        "model": req.model,
        "messages": msgs,
        "max_tokens": req.max_tokens,
        "stream": false,
    });
    if let Some(t) = req.temperature {
        body["temperature"] = json!(t);
    }
    if req.schema.is_some() {
        body["response_format"] = json!({"type": "json_object"});
    }
    body
}

fn anthropic_payload(req: &Request) -> Value {
    let mut sys: Vec<String> = Vec::new();
    if let Some(s) = system_with_schema(req) {
        sys.push(s);
    }
    let mut msgs: Vec<Value> = Vec::new();
    for (role, content) in &req.messages {
        if role == "system" {
            sys.push(content.clone());
        } else {
            msgs.push(json!({"role": role, "content": content}));
        }
    }
    let mut body = json!({
        "model": req.model,
        "messages": msgs,
        "max_tokens": req.max_tokens,
        "stream": false,
    });
    if !sys.is_empty() {
        body["system"] = json!(sys.join("\n\n"));
    }
    if let Some(t) = req.temperature {
        body["temperature"] = json!(t);
    }
    body
}

struct Completion {
    text: String,
    input_tokens: u64,
    output_tokens: u64,
    finish_reason: Option<String>,
}

fn parse_openai_response(v: &Value) -> Result<Completion, String> {
    let choice = v
        .get("choices")
        .and_then(|c| c.get(0))
        .ok_or("herdr.llmComplete: provider response has no choices")?;
    let text = choice
        .pointer("/message/content")
        .and_then(|c| c.as_str())
        .ok_or("herdr.llmComplete: provider response has no message content")?
        .to_string();
    Ok(Completion {
        text,
        input_tokens: v.pointer("/usage/prompt_tokens").and_then(|t| t.as_u64()).unwrap_or(0),
        output_tokens: v.pointer("/usage/completion_tokens").and_then(|t| t.as_u64()).unwrap_or(0),
        finish_reason: choice
            .get("finish_reason")
            .and_then(|f| f.as_str())
            .map(str::to_string),
    })
}

fn parse_anthropic_response(v: &Value) -> Result<Completion, String> {
    let blocks = v
        .get("content")
        .and_then(|c| c.as_array())
        .ok_or("herdr.llmComplete: provider response has no content")?;
    let text: String = blocks
        .iter()
        .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("text"))
        .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
        .collect::<Vec<_>>()
        .join("");
    if text.is_empty() {
        return Err("herdr.llmComplete: provider response has no text block".into());
    }
    Ok(Completion {
        text,
        input_tokens: v.pointer("/usage/input_tokens").and_then(|t| t.as_u64()).unwrap_or(0),
        output_tokens: v.pointer("/usage/output_tokens").and_then(|t| t.as_u64()).unwrap_or(0),
        finish_reason: v
            .get("stop_reason")
            .and_then(|f| f.as_str())
            .map(str::to_string),
    })
}

fn mock_completion(req: &Request) -> Completion {
    let last = req
        .messages
        .last()
        .map(|(_, c)| c.as_str())
        .unwrap_or("");
    let text = if req.schema.is_some() {
        json!({"mock": true, "echo": last.chars().take(200).collect::<String>()})
            .to_string()
    } else {
        format!("mock completion: {}", last.chars().take(200).collect::<String>())
    };
    Completion {
        input_tokens: (last.len() / 4) as u64 + 1,
        output_tokens: (text.len() / 4) as u64 + 1,
        text,
        finish_reason: Some("stop".into()),
    }
}

fn http_post(
    url: &str,
    headers: &[(&str, String)],
    body: &Value,
    timeout: Duration,
    secret: Option<&str>,
) -> Result<Value, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into();
    let mut req = agent.post(url);
    for (k, v) in headers {
        req = req.header(*k, v.as_str());
    }
    let mut resp = req
        .send_json(body)
        .map_err(|e| format!("herdr.llmComplete: provider request failed: {}", redact(&e.to_string(), secret)))?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("herdr.llmComplete: provider response read failed: {e}"))?;
    if !(200..300).contains(&status) {
        let excerpt: String = redact(&text, secret).chars().take(300).collect();
        return Err(format!(
            "herdr.llmComplete: provider HTTP {status}: {excerpt}"
        ));
    }
    serde_json::from_str(&text)
        .map_err(|e| format!("herdr.llmComplete: provider response is not JSON: {e}"))
}

fn redact(text: &str, secret: Option<&str>) -> String {
    match secret {
        Some(s) if !s.is_empty() => text.replace(s, "[redacted]"),
        _ => text.to_string(),
    }
}

fn call_provider(
    cfg: &Config,
    req: &Request,
    get_env: &dyn Fn(&str) -> Option<String>,
) -> Result<Completion, String> {
    let prov = &cfg.providers[&req.provider];
    if prov.kind == "mock" {
        return Ok(mock_completion(req));
    }
    let key = match (&prov.api_key_env, &prov.token_file) {
        (None, Some(path)) => {
            let text = std::fs::read_to_string(path).map_err(|_| {
                format!(
                    "herdr.llmComplete: no API key — token_file for provider {:?} is unreadable (named no-key)",
                    req.provider
                )
            })?;
            Some(text.trim().to_string()).filter(|v| !v.is_empty()).ok_or_else(|| {
                format!(
                    "herdr.llmComplete: no API key — token_file for provider {:?} is empty (named no-key)",
                    req.provider
                )
            }).map(Some)?
        }
        (api_key_env, _) => match api_key_env {
        Some(name) => {
            if name.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                return Err(format!(
                    "herdr.llmComplete: provider {:?} api_key_env {name:?} is not an env var name",
                    req.provider
                ));
            }
            Some(get_env(name).filter(|v| !v.is_empty()).ok_or_else(|| {
                format!(
                    "herdr.llmComplete: no API key — env {name} is unset/empty \
                     (provider {:?}); set it in the host environment, never in config or mod JS",
                    req.provider
                )
            })?)
        }
        None => None,
        },
    };
    match prov.kind.as_str() {
        "anthropic" => {
            let base = validate_base_url(
                prov.base_url.as_deref().unwrap_or("https://api.anthropic.com"),
            )?;
            let key = key.ok_or(
                "herdr.llmComplete: anthropic provider needs api_key_env in config",
            )?;
            let v = http_post(
                &format!("{base}/v1/messages"),
                &[
                    ("x-api-key", key.clone()),
                    ("anthropic-version", "2023-06-01".into()),
                ],
                &anthropic_payload(req),
                req.timeout,
                Some(&key),
            )?;
            parse_anthropic_response(&v)
        }
        _ => {
            // OpenAI-compatible (OpenAI, Ollama/vLLM/LM Studio…).
            let base = validate_base_url(
                prov.base_url.as_deref().unwrap_or("https://api.openai.com/v1"),
            )?;
            let mut headers: Vec<(&str, String)> = Vec::new();
            if let Some(k) = &key {
                headers.push(("authorization", format!("Bearer {k}")));
            }
            let v = http_post(
                &format!("{base}/chat/completions"),
                &headers,
                &openai_payload(req),
                req.timeout,
                key.as_deref(),
            )?;
            parse_openai_response(&v)
        }
    }
}

fn extract_json_value(text: &str) -> Option<Value> {
    let t = text.trim();
    let t = t
        .strip_prefix("```json")
        .or_else(|| t.strip_prefix("```"))
        .map(|s| s.trim().strip_suffix("```").unwrap_or(s).trim())
        .unwrap_or(t);
    serde_json::from_str(t).ok()
}

/// Execute one llmComplete host request.
pub fn execute(params_json: &str, ctx: &LlmContext) -> Result<Value, String> {
    execute_with_env(params_json, ctx, &|name| std::env::var(name).ok())
}

fn execute_with_env(
    params_json: &str,
    ctx: &LlmContext,
    get_env: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    if !ctx.live {
        return Err(
            "herdr.llmComplete is not available in demo (no live hc); \
             nothing is faked — run the TUI live with a configured provider"
                .into(),
        );
    }
    let text = std::fs::read_to_string(&ctx.config_path).map_err(|_| {
        format!(
            "herdr.llmComplete: no herdr-cm config at {} — create it with \
             [models] fast = \"provider/model\" and [providers.<name>] \
             api_key_env = \"ENV_NAME\" (secret stays in the environment)",
            ctx.config_path.display()
        )
    })?;
    let cfg = parse_config(&text)?;
    let req = parse_request(params_json, &cfg)?;
    // Budgets (host process-wide; see module docs).
    if CALLS.load(Ordering::SeqCst) >= cfg.max_calls {
        return Err(format!(
            "herdr.llmComplete: host call budget exceeded ({} calls)",
            cfg.max_calls
        ));
    }
    if TOKENS.load(Ordering::SeqCst) >= cfg.max_tokens {
        return Err(format!(
            "herdr.llmComplete: host token budget exceeded ({} tokens)",
            cfg.max_tokens
        ));
    }
    if let Some(cap) = cfg.max_cost_usd {
        if COST_MICROS.load(Ordering::SeqCst) as f64 / 1e6 >= cap {
            return Err(format!(
                "herdr.llmComplete: host cost budget exceeded (${cap})"
            ));
        }
    }
    if IN_FLIGHT.load(Ordering::SeqCst) >= cfg.max_concurrent {
        return Err(format!(
            "herdr.llmComplete: too many concurrent LLM calls (max {})",
            cfg.max_concurrent
        ));
    }
    IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
    let _guard = InFlight;
    // Fallback order from routing config; audit names it.
    let mut req = req;
    let mut fallback_from: Vec<String> = Vec::new();
    let mut completion = match call_provider(&cfg, &req, get_env) {
        Ok(c) => c,
        Err(first_err) => {
            let mut last_err = first_err;
            let mut done = None;
            for fb in req.fallbacks.clone() {
                fallback_from.push(format!("{}/{}", req.provider, req.model));
                if let Some((p, m)) = fb.split_once('/') {
                    if cfg.providers.contains_key(p) {
                        req.provider = p.to_string();
                        req.model = m.to_string();
                        match call_provider(&cfg, &req, get_env) {
                            Ok(c) => { done = Some(c); break; }
                            Err(e) => last_err = e,
                        }
                    }
                }
            }
            match done {
                Some(c) => c,
                None => return Err(format!(
                    "{last_err} (fallback exhausted: {})",
                    fallback_from.join(", ")
                )),
            }
        }
    };
    CALLS.fetch_add(1, Ordering::SeqCst);
    // Structured output: parse, retry once with a repair
    // instruction on invalid JSON (counts as a second call).
    let mut value: Option<Value> = None;
    if req.schema.is_some() {
        value = extract_json_value(&completion.text);
        if value.is_none() {
            let mut retry = req.clone();
            retry.messages.push(("assistant".into(), completion.text.clone()));
            retry.messages.push((
                "user".into(),
                "That was not valid JSON for the schema. Reply with only the JSON value.".into(),
            ));
            let second = call_provider(&cfg, &retry, get_env)?;
            CALLS.fetch_add(1, Ordering::SeqCst);
            completion.input_tokens += second.input_tokens;
            completion.output_tokens += second.output_tokens;
            completion.text = second.text;
            completion.finish_reason = second.finish_reason;
            value = extract_json_value(&completion.text);
            if value.is_none() {
                return Err(
                    "herdr.llmComplete: structured output was not valid JSON after one retry"
                        .into(),
                );
            }
        }
    }
    let total = completion.input_tokens + completion.output_tokens;
    TOKENS.fetch_add(total, Ordering::SeqCst);
    let prov = &cfg.providers[&req.provider];
    let cost = match (prov.input_cost_per_mtok, prov.output_cost_per_mtok) {
        (Some(i), Some(o)) => {
            let c = completion.input_tokens as f64 * i / 1e6
                + completion.output_tokens as f64 * o / 1e6;
            COST_MICROS.fetch_add((c * 1e6) as u64, Ordering::SeqCst);
            Some(c)
        }
        _ => None,
    };
    let mut out = Map::new();
    out.insert("text".into(), json!(completion.text));
    if let Some(v) = value {
        out.insert("value".into(), v);
    }
    out.insert("provider".into(), json!(req.provider));
    if let Some(r) = &req.role {
        out.insert("role".into(), json!(r));
    }
    if !fallback_from.is_empty() {
        out.insert("fallbackFrom".into(), json!(fallback_from));
    }
    out.insert("model".into(), json!(req.model));
    out.insert(
        "usage".into(),
        json!({
            "inputTokens": completion.input_tokens,
            "outputTokens": completion.output_tokens,
            "totalTokens": total,
        }),
    );
    out.insert(
        "costUsd".into(),
        cost.map(|c| json!(c)).unwrap_or(Value::Null),
    );
    out.insert(
        "finishReason".into(),
        completion.finish_reason.map(|f| json!(f)).unwrap_or(Value::Null),
    );
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn ctx_with_config(body: &str) -> (LlmContext, PathBuf) {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "rtui-llm-test-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("config.toml");
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(body.as_bytes()).unwrap();
        (
            LlmContext {
                config_path: path,
                live: true,
            },
            dir,
        )
    }

    const MOCK_CFG: &str = r#"
[models]
fast = "mock/test-model"
allow = ["mock/*"]
[providers.mock]
kind = "mock"
input_cost_per_mtok = 1.0
output_cost_per_mtok = 2.0
[budgets]
max_llm_calls = 1000
"#;

    #[test]
    fn mock_completion_structured_and_cost() {
        let (ctx, _d) = ctx_with_config(MOCK_CFG);
        let out = execute_with_env(
            r#"{"params":{"prompt":"hello","schema":{"type":"object"}},"timeout_ms":5000}"#,
            &ctx,
            &|_| None,
        )
        .unwrap();
        assert_eq!(out["provider"], "mock");
        assert_eq!(out["value"]["mock"], true);
        assert!(out["usage"]["totalTokens"].as_u64().unwrap() > 0);
        assert!(out["costUsd"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn demo_and_missing_config_and_no_key_reject() {
        let (mut ctx, _d) = ctx_with_config(MOCK_CFG);
        ctx.live = false;
        let e = execute_with_env(r#"{"params":{"prompt":"x"}}"#, &ctx, &|_| None)
            .unwrap_err();
        assert!(e.contains("demo"), "{e}");
        ctx.live = true;
        ctx.config_path = PathBuf::from("/nonexistent/herdr-cm/config.toml");
        let e = execute_with_env(r#"{"params":{"prompt":"x"}}"#, &ctx, &|_| None)
            .unwrap_err();
        assert!(e.contains("no herdr-cm config"), "{e}");
        let (ctx, _d) = ctx_with_config(
            "[models]\nfast=\"openai/gpt-x\"\n[providers.openai]\napi_key_env=\"HERDR_CM_TEST_KEY_XYZ\"\n",
        );
        let e = execute_with_env(r#"{"params":{"prompt":"x"}}"#, &ctx, &|_| None)
            .unwrap_err();
        assert!(e.contains("HERDR_CM_TEST_KEY_XYZ"), "{e}");
        assert!(!e.contains("sk-"), "{e}");
    }

    #[test]
    fn allowlist_unknown_and_tool_role_reject() {
        let (ctx, _d) = ctx_with_config(MOCK_CFG);
        let e = execute_with_env(
            r#"{"params":{"model":"mock/other","prompt":"x","apiKey":"sk-nope"}}"#,
            &ctx,
            &|_| None,
        )
        .unwrap_err();
        assert!(e.contains("unknown param"), "{e}");
        let e = execute_with_env(
            r#"{"params":{"messages":[{"role":"tool","content":"x"}]}}"#,
            &ctx,
            &|_| None,
        )
        .unwrap_err();
        assert!(e.contains("tool-less"), "{e}");
        let (ctx, _d) = ctx_with_config(
            "[models]\nfast=\"mock/a\"\nallow=[\"other/*\"]\n[providers.mock]\nkind=\"mock\"\n",
        );
        let e = execute_with_env(r#"{"params":{"prompt":"x"}}"#, &ctx, &|_| None)
            .unwrap_err();
        assert!(e.contains("models.allow"), "{e}");
    }

    #[test]
    fn base_url_and_payloads_and_parsers() {
        assert!(validate_base_url("https://api.openai.com/v1").is_ok());
        assert!(validate_base_url("http://localhost:11434/v1").is_ok());
        assert!(validate_base_url("http://evil.example/v1").is_err());
        assert!(validate_base_url("https://user@evil.example").is_err());
        let cfg = parse_config(MOCK_CFG).unwrap();
        let req = parse_request(
            r#"{"params":{"system":"s","prompt":"p","maxTokens":10}}"#,
            &cfg,
        )
        .unwrap();
        assert_eq!(openai_payload(&req)["messages"][0]["role"], "system");
        assert_eq!(anthropic_payload(&req)["system"], "s");
        let c = parse_openai_response(&json!({
            "choices":[{"message":{"content":"hi"},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":3,"completion_tokens":2}
        }))
        .unwrap();
        assert_eq!((c.text.as_str(), c.input_tokens), ("hi", 3));
        let c = parse_anthropic_response(&json!({
            "content":[{"type":"text","text":"yo"}],
            "stop_reason":"end_turn",
            "usage":{"input_tokens":5,"output_tokens":1}
        }))
        .unwrap();
        assert_eq!(c.output_tokens, 1);
        assert_eq!(extract_json_value("```json\n{\"a\":1}\n```").unwrap()["a"], 1);
    }
}
