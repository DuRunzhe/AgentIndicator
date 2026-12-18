//! Public model prices and the estimate they produce.
//!
//! The agents that record a real cost keep it. A record with tokens but no
//! recorded cost is estimated from the open [models.dev](https://models.dev)
//! catalog: its token split (uncached input, cache read, cache write, output)
//! is multiplied by the public USD-per-million-token prices. The catalog is
//! cached under the platform cache directory and refreshed once a day; a failed
//! refresh keeps the previous copy in use.
//!
//! These are estimates, not an account bill: prices are the catalog's base
//! rates (the API's tiered/context overrides are not applied), and the source
//! date is carried into the snapshot so the menu can say how fresh it is.

use crate::usage::{AgentUsage, Cost, TokenCounts, UsageSnapshot};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::{Arc, Mutex, RwLock},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use time::OffsetDateTime;

pub const SOURCE: &str = "models.dev";
pub const API_URL: &str = "https://models.dev/api.json";
const CACHE_FILE: &str = "models-dev-prices.json";
const CACHE_MAX_AGE: u64 = 24 * 60 * 60;
const RETRY_AFTER: Duration = Duration::from_secs(30 * 60);
// The catalog is a few megabytes and links can be slow; this runs in its own
// thread once a day, so a generous deadline does not hold up the table.
const FETCH_TIMEOUT_SECONDS: u64 = 300;
const TOKENS_PER_PRICE_UNIT: f64 = 1_000_000.0;

/// The catalog stamp shown beside the cost table.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PriceInfo {
    pub source: &'static str,
    pub fetched_at: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelPrice {
    /// USD per million tokens.
    pub input: f64,
    /// USD per million tokens.
    pub output: f64,
    pub cache_read: Option<f64>,
    pub cache_write: Option<f64>,
}

impl ModelPrice {
    fn cost(&self, tokens: &TokenCounts) -> f64 {
        let uncached = tokens
            .input
            .saturating_sub(tokens.input_cached)
            .saturating_sub(tokens.input_cache_write);
        let cache_read = self.cache_read.unwrap_or(self.input);
        let cache_write = self.cache_write.unwrap_or(self.input);
        (uncached as f64 * self.input
            + tokens.input_cached as f64 * cache_read
            + tokens.input_cache_write as f64 * cache_write
            + tokens.output as f64 * self.output)
            / TOKENS_PER_PRICE_UNIT
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PriceEntry {
    model: String,
    /// Normalized lookup key: lower-case, without a provider prefix or a
    /// trailing release date. It lets a dated log id find the catalog's alias.
    key: String,
    provider: String,
    canonical: Option<String>,
    price: ModelPrice,
}

/// The parsed models.dev catalog, kept in the shape the cache stores.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PriceBook {
    #[serde(default)]
    fetched_at: u64,
    #[serde(default)]
    entries: Vec<PriceEntry>,
}

impl PriceBook {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn info(&self) -> Option<PriceInfo> {
        (!self.is_empty()).then_some(PriceInfo {
            source: SOURCE,
            fetched_at: self.fetched_at,
        })
    }

    fn parse_api(text: &str, fetched_at: u64) -> Option<Self> {
        let root: Value = serde_json::from_str(text).ok()?;
        Self::from_value(&root, fetched_at)
    }

    fn from_value(root: &Value, fetched_at: u64) -> Option<Self> {
        let providers = root.as_object()?;
        let mut entries = Vec::new();
        for (provider_key, provider) in providers {
            let Some(models) = provider.get("models").and_then(Value::as_object) else {
                continue;
            };
            let provider = provider
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or(provider_key);
            for (model_key, model) in models {
                let Some(cost) = model.get("cost").and_then(Value::as_object) else {
                    continue;
                };
                let Some(price) = price_from(cost) else {
                    continue;
                };
                let id = model.get("id").and_then(Value::as_str).unwrap_or(model_key);
                entries.push(PriceEntry {
                    model: id.to_owned(),
                    key: normalized_model(id),
                    provider: provider.to_owned(),
                    canonical: model
                        .get("canonical_model_id")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    price,
                });
            }
        }
        (!entries.is_empty()).then_some(Self {
            fetched_at,
            entries,
        })
    }

    pub fn lookup(&self, model: &str, hint: Option<&str>) -> Option<&ModelPrice> {
        let model = model.trim();
        if model.is_empty() {
            return None;
        }
        let mut candidates: Vec<&PriceEntry> = self
            .entries
            .iter()
            .filter(|entry| entry.model.eq_ignore_ascii_case(model))
            .collect();
        if candidates.is_empty() {
            let key = normalized_model(model);
            if key.is_empty() {
                return None;
            }
            candidates = self
                .entries
                .iter()
                .filter(|entry| entry.key == key)
                .collect();
        }
        if candidates.is_empty() {
            return None;
        }
        candidates.sort_by(|left, right| {
            provider_rank(left, model, hint)
                .cmp(&provider_rank(right, model, hint))
                .then_with(|| left.provider.cmp(&right.provider))
                .then_with(|| left.model.cmp(&right.model))
        });
        candidates.first().map(|entry| &entry.price)
    }

    pub fn estimate(&self, model: &str, hint: Option<&str>, tokens: &TokenCounts) -> Option<f64> {
        self.lookup(model, hint).map(|price| price.cost(tokens))
    }

    fn is_fresh(&self, now: u64) -> bool {
        self.fetched_at > 0 && now.saturating_sub(self.fetched_at) < CACHE_MAX_AGE
    }
}

fn price_from(cost: &Map<String, Value>) -> Option<ModelPrice> {
    let input = usd(cost.get("input"))?;
    let output = usd(cost.get("output"))?;
    Some(ModelPrice {
        input,
        output,
        cache_read: usd(cost.get("cache_read")),
        cache_write: usd(cost.get("cache_write")),
    })
}

fn usd(value: Option<&Value>) -> Option<f64> {
    value
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value >= 0.0)
}

/// Lower-case and strip decorations an agent may add to a model id. Exact
/// catalogue ids are tried before this key, so the normalization can only add
/// matches; it never hides one.
fn normalized_model(model: &str) -> String {
    let mut key = model.trim().to_ascii_lowercase();
    if let Some(index) = key.rfind('/') {
        if index + 1 < key.len() {
            key = key[index + 1..].to_owned();
        }
    }
    if let Some(index) = key.find('[') {
        key.truncate(index);
    }
    let bytes = key.as_bytes();
    let len = bytes.len();
    if len >= 11
        && bytes[len - 11] == b'-'
        && bytes[len - 10..len - 6]
            .iter()
            .all(|byte| byte.is_ascii_digit())
        && bytes[len - 6] == b'-'
        && bytes[len - 5..len - 3]
            .iter()
            .all(|byte| byte.is_ascii_digit())
        && bytes[len - 3] == b'-'
        && bytes[len - 2..len].iter().all(|byte| byte.is_ascii_digit())
    {
        key.truncate(len - 11);
    } else if len >= 9
        && bytes[len - 9] == b'-'
        && bytes[len - 8..].iter().all(|byte| byte.is_ascii_digit())
    {
        key.truncate(len - 9);
    }
    key
}

fn provider_rank(entry: &PriceEntry, model: &str, hint: Option<&str>) -> u8 {
    if hint.is_some_and(|hint| entry.provider.eq_ignore_ascii_case(hint)) {
        return 0;
    }
    if family_provider(model).is_some_and(|provider| entry.provider.eq_ignore_ascii_case(provider))
    {
        return 1;
    }
    if entry
        .canonical
        .as_deref()
        .and_then(|canonical| canonical.split('/').next())
        .is_some_and(|provider| entry.provider.eq_ignore_ascii_case(provider))
    {
        return 2;
    }
    3
}

fn family_provider(model: &str) -> Option<&'static str> {
    let key = normalized_model(model);
    if key == "claude" || key.starts_with("claude-") {
        Some("anthropic")
    } else if key.starts_with("gpt-")
        || key.starts_with("chatgpt-")
        || key.starts_with("codex-")
        || ["o1-", "o3-", "o4-"]
            .iter()
            .any(|prefix| key.starts_with(prefix))
    {
        Some("openai")
    } else if key.starts_with("gemini-") {
        Some("google")
    } else if key.starts_with("deepseek-") {
        Some("deepseek")
    } else if key.starts_with("grok-") {
        Some("xai")
    } else {
        None
    }
}

fn provider_hint(kind: &str) -> Option<&'static str> {
    match kind {
        "Claude" => Some("anthropic"),
        "Codex" => Some("openai"),
        "DeepSeek" => Some("deepseek"),
        "Gemini" => Some("google"),
        "Grok" => Some("xai"),
        _ => None,
    }
}

/// Add estimates to every agent whose records lack a recorded cost and then
/// rebuild the total. Recorded amounts are never replaced.
pub fn apply_pricing(snapshot: &mut UsageSnapshot, book: &PriceBook) {
    if book.is_empty() {
        snapshot.pricing = None;
        return;
    }
    snapshot.pricing = book.info();
    for agent in &mut snapshot.agents {
        let AgentUsage {
            kind,
            counts,
            unpriced,
            ..
        } = agent;
        let Some(counts) = counts.as_mut() else {
            continue;
        };
        if unpriced.is_empty() {
            continue;
        }
        let mut amount = 0.0;
        let mut priced = false;
        let mut missing = false;
        for (model, tokens) in unpriced.iter() {
            if tokens.input == 0 && tokens.output == 0 {
                continue;
            }
            match book.estimate(model, provider_hint(kind), tokens) {
                Some(cost) => {
                    amount += cost;
                    priced = true;
                }
                None => missing = true,
            }
        }
        if priced {
            let estimate = Cost::estimated(amount, missing);
            counts.cost = Some(match counts.cost {
                Some(recorded) => recorded.join(estimate),
                None => estimate,
            });
        } else if missing {
            if let Some(recorded) = counts.cost.as_mut() {
                recorded.partial = true;
            }
        }
    }
    let mut total = TokenCounts::default();
    for agent in &snapshot.agents {
        if let Some(counts) = &agent.counts {
            total.add(counts);
        }
    }
    snapshot.total = total;
}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// `YYYY-MM-DD` in UTC for the catalog stamp. Empty when the timestamp is
/// outside the representable range.
pub fn date_label(fetched_at: u64) -> String {
    if fetched_at == 0 {
        return String::new();
    }
    i64::try_from(fetched_at)
        .ok()
        .and_then(|seconds| OffsetDateTime::from_unix_timestamp(seconds).ok())
        .map(|moment| moment.date().to_string())
        .unwrap_or_default()
}

/// The cache directory the price list and the exchange-rate table share.
pub(crate) fn cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|root| root.join("agent-status-indicator"))
}

fn cache_path() -> Option<PathBuf> {
    cache_dir().map(|root| root.join(CACHE_FILE))
}

pub fn load_cached() -> PriceBook {
    let Some(path) = cache_path() else {
        return PriceBook::empty();
    };
    let Ok(bytes) = fs::read(path) else {
        return PriceBook::empty();
    };
    serde_json::from_slice::<PriceBook>(&bytes)
        .ok()
        .filter(|book| !book.is_empty())
        .unwrap_or_default()
}

fn save_cached(book: &PriceBook) {
    let Some(path) = cache_path() else {
        return;
    };
    let Some(parent) = path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    if fs::File::create(&temporary)
        .ok()
        .and_then(|file| serde_json::to_writer(file, book).ok())
        .is_some()
    {
        let _ = fs::rename(temporary, path);
    }
}

fn fetch_book() -> Option<PriceBook> {
    let output = Command::new("curl")
        .args([
            "-fsSL",
            "--compressed",
            "--connect-timeout",
            "10",
            "--max-time",
            &FETCH_TIMEOUT_SECONDS.to_string(),
            API_URL,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    PriceBook::parse_api(&String::from_utf8(output.stdout).ok()?, now_seconds())
}

/// The catalog shared by the usage worker and its background refresh.
pub struct PriceStore {
    book: RwLock<Arc<PriceBook>>,
    refresh: Mutex<RefreshState>,
}

#[derive(Default)]
struct RefreshState {
    refreshing: bool,
    last_attempt: Option<Instant>,
}

impl PriceStore {
    pub fn load() -> Self {
        Self {
            book: RwLock::new(Arc::new(load_cached())),
            refresh: Mutex::new(RefreshState::default()),
        }
    }

    pub fn book(&self) -> Arc<PriceBook> {
        match self.book.read() {
            Ok(book) => Arc::clone(&book),
            Err(poisoned) => Arc::clone(&poisoned.into_inner()),
        }
    }

    /// Start one background download when the cached catalog is stale. Failed
    /// attempts wait [`RETRY_AFTER`] before trying again, so an offline machine
    /// does not spawn a download on every scan.
    pub fn refresh_if_due(self: &Arc<Self>) {
        if self.book().is_fresh(now_seconds()) {
            return;
        }
        {
            let mut state = match self.refresh.lock() {
                Ok(state) => state,
                Err(poisoned) => poisoned.into_inner(),
            };
            if state.refreshing
                || state
                    .last_attempt
                    .is_some_and(|attempt| attempt.elapsed() < RETRY_AFTER)
            {
                return;
            }
            state.refreshing = true;
            state.last_attempt = Some(Instant::now());
        }
        let store = Arc::clone(self);
        thread::spawn(move || {
            if let Some(book) = fetch_book() {
                save_cached(&book);
                if let Ok(mut slot) = store.book.write() {
                    *slot = Arc::new(book);
                }
            }
            let mut state = match store.refresh.lock() {
                Ok(state) => state,
                Err(poisoned) => poisoned.into_inner(),
            };
            state.refreshing = false;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::CostSource;

    fn catalog() -> PriceBook {
        let api = r#"{
            "anthropic": {
                "id": "anthropic",
                "models": {
                    "claude-sonnet-4-5": {
                        "id": "claude-sonnet-4-5",
                        "cost": {"input": 3, "output": 15, "cache_read": 0.3, "cache_write": 3.75},
                        "canonical_model_id": "anthropic/claude-sonnet-4-5"
                    }
                }
            },
            "openai": {
                "id": "openai",
                "models": {
                    "gpt-5.4": {
                        "id": "gpt-5.4",
                        "cost": {"input": 2.5, "output": 15, "cache_read": 0.25},
                        "canonical_model_id": "openai/gpt-5.4"
                    }
                }
            },
            "deepseek": {
                "id": "deepseek",
                "models": {
                    "deepseek-v4-pro": {
                        "id": "deepseek-v4-pro",
                        "cost": {"input": 0.66, "output": 1.98, "cache_read": 0.022}
                    }
                }
            },
            "openrouter": {
                "id": "openrouter",
                "models": {
                    "deepseek/deepseek-v4-pro": {
                        "id": "deepseek/deepseek-v4-pro",
                        "cost": {"input": 99, "output": 99, "cache_read": 99},
                        "canonical_model_id": "deepseek/deepseek-v4-pro"
                    }
                }
            }
        }"#;
        PriceBook::parse_api(api, 1_791_000_000).expect("catalog")
    }

    fn tokens(input: u64, cached: u64, write: u64, output: u64) -> TokenCounts {
        TokenCounts {
            input,
            input_cached: cached,
            input_cache_write: write,
            output,
            cost: None,
        }
    }

    #[test]
    fn parses_models_dev_prices_per_million_tokens() {
        let book = catalog();
        let price = book
            .lookup("claude-sonnet-4-5", Some("anthropic"))
            .expect("price");
        assert_eq!(price.input, 3.0);
        assert_eq!(price.output, 15.0);
        assert_eq!(price.cache_read, Some(0.3));
        assert_eq!(price.cache_write, Some(3.75));
    }

    #[test]
    fn estimates_the_four_token_buckets() {
        let book = catalog();
        // 500k uncached input + 400k cache read + 100k cache write + 100k output
        let tokens = tokens(1_000_000, 400_000, 100_000, 100_000);
        let cost = book
            .estimate("claude-sonnet-4-5", Some("anthropic"), &tokens)
            .expect("estimate");
        let expected = 0.5 * 3.0 + 0.4 * 0.3 + 0.1 * 3.75 + 0.1 * 15.0;
        assert!((cost - expected).abs() < 1e-9, "{cost} != {expected}");
    }

    #[test]
    fn dated_ids_find_the_undated_catalog_alias() {
        let book = catalog();
        assert!(book
            .lookup("claude-sonnet-4-5-20250929", Some("anthropic"))
            .is_some());
        assert!(book
            .lookup("claude-sonnet-4-5[1m]", Some("anthropic"))
            .is_some());
        assert!(book.lookup("unknown-model", None).is_none());
    }

    #[test]
    fn a_model_from_another_family_still_matches_when_the_agent_hint_misses() {
        let book = catalog();
        // Claude Code can talk to a proxy whose model is DeepSeek's. The
        // family's own provider is preferred over the generic gateway.
        let price = book
            .lookup("deepseek-v4-pro", Some("anthropic"))
            .expect("price");
        assert_eq!(price.input, 0.66);
        assert_eq!(price.output, 1.98);
    }

    #[test]
    fn the_estimate_adds_to_a_recorded_cost_and_marks_a_missing_price_partial() {
        let book = catalog();
        let mut snapshot = UsageSnapshot::empty(crate::usage::Period::Day);
        {
            let claude = &mut snapshot.agents[0];
            let mut recorded = tokens(1_000_000, 0, 0, 0);
            recorded.cost = Some(Cost::recorded(1.0));
            claude.counts = Some(recorded);
            claude
                .unpriced
                .insert("claude-sonnet-4-5".into(), tokens(1_000_000, 0, 0, 0));
            claude
                .unpriced
                .insert("no-such-model".into(), tokens(10, 0, 0, 0));
            snapshot.has_data = true;
            snapshot.total = recorded;
        }

        apply_pricing(&mut snapshot, &book);

        let cost = snapshot.agents[0]
            .counts
            .as_ref()
            .and_then(|counts| counts.cost)
            .expect("cost");
        assert!((cost.usd - 4.0).abs() < 1e-9, "1 recorded + 3 estimated");
        assert_eq!(cost.source, CostSource::Mixed);
        assert!(
            cost.partial,
            "the unknown model leaves the amount a lower bound"
        );
        assert_eq!(snapshot.total.cost, Some(cost));
        assert_eq!(
            snapshot.pricing.as_ref().map(|info| info.source),
            Some(SOURCE)
        );
    }

    #[test]
    fn a_model_without_a_public_price_leaves_cost_empty() {
        let book = catalog();
        let mut snapshot = UsageSnapshot::empty(crate::usage::Period::Day);
        snapshot.agents[0].counts = Some(tokens(100, 0, 0, 10));
        snapshot.agents[0]
            .unpriced
            .insert("no-such-model".into(), tokens(100, 0, 0, 10));
        apply_pricing(&mut snapshot, &book);
        assert!(snapshot.agents[0]
            .counts
            .as_ref()
            .is_some_and(|counts| counts.cost.is_none()));
    }

    #[test]
    fn a_price_book_round_trips_through_the_cache_format() {
        let book = catalog();
        let text = serde_json::to_string(&book).expect("serialise");
        let back: PriceBook = serde_json::from_str(&text).expect("deserialise");
        assert_eq!(back.fetched_at, 1_791_000_000);
        assert_eq!(
            back.lookup("claude-sonnet-4-5", Some("anthropic")),
            book.lookup("claude-sonnet-4-5", Some("anthropic"))
        );
    }

    #[test]
    fn the_source_date_is_iso() {
        assert_eq!(date_label(1_791_000_000), "2026-10-03");
        assert_eq!(date_label(0), "");
    }
}
