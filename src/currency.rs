//! The currency the cost row is shown in.
//!
//! Every agent records its cost in USD and the models.dev price list quotes USD
//! per million tokens, so the amount itself is always a dollar figure. The row
//! prints it in the currency that belongs to the selected language — converted
//! with a USD-based rate table fetched once a day from
//! [open.er-api.com](https://open.er-api.com) and cached under the platform
//! cache directory — and writes it the way that language writes its money
//! (symbol side, decimal mark, thousands separator, minor units).
//!
//! A failed refresh keeps the previous copy in use. With no copy at all — a
//! fresh install that is offline, or the first seconds of the first launch —
//! the row falls back to the exact form it used before conversion existed:
//! `$` with two decimals. That is the one figure that is never wrong, because
//! it is the unit the records are in.

use crate::i18n;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    process::Command,
    sync::{Arc, Mutex, OnceLock, RwLock},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const API_URL: &str = "https://open.er-api.com/v6/latest/USD";
const CACHE_FILE: &str = "fx-rates.json";
const CACHE_MAX_AGE: u64 = 24 * 60 * 60;
const RETRY_AFTER: Duration = Duration::from_secs(30 * 60);
// One small JSON document; the long deadline is only there so a slow link on
// the daily refresh cannot hold the thread open forever.
const FETCH_TIMEOUT_SECONDS: u64 = 60;
const APPROXIMATION: &str = "≈";
/// The unit the records are in, and the fallback when no rate is known.
const BASE_CODE: &str = "USD";
const FALLBACK_SYMBOL: &str = "$";
const FALLBACK_DECIMALS: u8 = 2;

/// How one language writes money: which currency, where the symbol goes, and
/// which characters separate the groups and the minor units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Money {
    /// ISO 4217 code, used to look the rate up and to name the currency in the
    /// note line.
    pub code: &'static str,
    pub symbol: &'static str,
    /// `true` for `¥1,234.57`, `false` for `1.234,57 €`.
    pub prefix: bool,
    /// A space between the symbol and the number (`1 234,57 ₽`).
    pub space: bool,
    /// Minor units shown. Currencies without them get none: `¥1,235`.
    pub decimals: u8,
    pub group: char,
    pub decimal: char,
}

const fn money(
    code: &'static str,
    symbol: &'static str,
    prefix: bool,
    space: bool,
    decimals: u8,
    group: char,
    decimal: char,
) -> Money {
    Money {
        code,
        symbol,
        prefix,
        space,
        decimals,
        group,
        decimal,
    }
}

/// The currency a language bills in. Simplified Chinese is the fallback
/// language, so it is written once as the wildcard arm.
pub fn money_for(locale: &str) -> Money {
    match locale {
        "en" => money("USD", "$", true, false, 2, ',', '.'),
        "zh-Hant" => money("TWD", "NT$", true, false, 2, ',', '.'),
        "ja" => money("JPY", "¥", true, false, 0, ',', '.'),
        "ko" => money("KRW", "₩", true, false, 0, ',', '.'),
        "id" => money("IDR", "Rp", true, false, 0, '.', ','),
        "ms" => money("MYR", "RM", true, false, 2, ',', '.'),
        "vi" => money("VND", "₫", false, true, 0, '.', ','),
        // The euro is written after the amount everywhere it is the local
        // currency, with the German/Dutch grouping in Spain and Italy.
        "es" => money("EUR", "€", false, true, 2, '.', ','),
        "fr" => money("EUR", "€", false, true, 2, ' ', ','),
        "it" => money("EUR", "€", false, true, 2, '.', ','),
        "de" => money("EUR", "€", false, true, 2, '.', ','),
        "ru" => money("RUB", "₽", false, true, 2, ' ', ','),
        "tr" => money("TRY", "₺", true, false, 2, '.', ','),
        _ => money("CNY", "¥", true, false, 2, ',', '.'),
    }
}

/// The USD form, written with the selected language's separators. `US$` rather
/// than `$` wherever the local currency is something else, so an offline German
/// menu never shows `$` next to a euro-shaped number.
fn usd_fallback(locale: &str) -> Money {
    let local = money_for(locale);
    Money {
        code: BASE_CODE,
        symbol: if local.code == BASE_CODE {
            FALLBACK_SYMBOL
        } else {
            "US$"
        },
        decimals: FALLBACK_DECIMALS,
        ..local
    }
}

/// USD-based rates, kept in the shape the cache stores.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Rates {
    #[serde(default)]
    fetched_at: u64,
    #[serde(default)]
    rates: BTreeMap<String, f64>,
}

impl Rates {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.rates.is_empty()
    }

    /// When the table was published, for the note line. Zero when unknown.
    pub fn fetched_at(&self) -> u64 {
        self.fetched_at
    }

    pub fn rate(&self, code: &str) -> Option<f64> {
        if code == BASE_CODE {
            return Some(1.0);
        }
        self.rates
            .get(code)
            .copied()
            .filter(|rate| rate.is_finite() && *rate > 0.0)
    }

    fn is_fresh(&self, now: u64) -> bool {
        !self.is_empty()
            && self.fetched_at > 0
            && now.saturating_sub(self.fetched_at) < CACHE_MAX_AGE
    }

    fn parse_api(text: &str, fallback_stamp: u64) -> Option<Self> {
        let root: Value = serde_json::from_str(text).ok()?;
        // The service answers 200 with `result: "error"` when the base is not
        // supported, so the field is checked rather than the status alone.
        if root.get("result").and_then(Value::as_str) != Some("success") {
            return None;
        }
        let table = root.get("rates")?.as_object()?;
        let mut rates = BTreeMap::new();
        for (code, value) in table {
            if let Some(rate) = value.as_f64() {
                if rate.is_finite() && rate > 0.0 {
                    rates.insert(code.clone(), rate);
                }
            }
        }
        if rates.is_empty() {
            return None;
        }
        let fetched_at = root
            .get("time_last_update_unix")
            .and_then(Value::as_u64)
            .filter(|stamp| *stamp > 0)
            .unwrap_or(fallback_stamp);
        Some(Self { fetched_at, rates })
    }
}

/// The figure for one cell: the amount in the language's currency, with the
/// approximation sign when part of it was estimated.
pub fn format(usd: f64, approx: bool) -> String {
    format_with(&i18n::current_locale(), &rates(), usd, approx)
}

/// The note line's conversion half, or `None` when the row shows dollars.
pub fn rate_note() -> Option<String> {
    rate_note_with(&i18n::current_locale(), &rates())
}

pub(crate) fn rate_note_with(locale: &str, rates: &Rates) -> Option<String> {
    let (money, _) = conversion(locale, rates)?;
    let date = crate::pricing::date_label(rates.fetched_at());
    if date.is_empty() {
        return None;
    }
    Some(
        i18n::text_for_locale("usage_cost_rate_note", locale)
            .replace("{currency}", money.code)
            .replace("{date}", &date),
    )
}

/// The currency and rate the row is written with, or `None` when it stays in
/// USD (English, or no rate table yet).
fn conversion(locale: &str, rates: &Rates) -> Option<(Money, f64)> {
    let money = money_for(locale);
    let rate = rates.rate(money.code)?;
    (money.code != BASE_CODE).then_some((money, rate))
}

pub(crate) fn format_with(locale: &str, rates: &Rates, usd: f64, approx: bool) -> String {
    let (money, amount) = match conversion(locale, rates) {
        Some((money, rate)) => (money, usd * rate),
        None => (usd_fallback(locale), usd),
    };
    let sign = if approx { APPROXIMATION } else { "" };
    format!("{sign}{}", amount_text(amount, &money))
}

fn amount_text(value: f64, money: &Money) -> String {
    // Scaling, rounding and scaling back keeps the minor units stable: the
    // amounts are f64 sums and `0.145` must not lose its last digit.
    let factor = 10f64.powi(i32::from(money.decimals));
    let rounded = (value * factor).round() / factor;
    let magnitude = rounded.abs();
    let whole = magnitude.trunc();
    let minor = ((magnitude - whole) * factor).round() as u64;
    let grouped = group_digits(whole, money.group);
    let mut number = grouped;
    if money.decimals > 0 {
        number.push(money.decimal);
        number.push_str(&format!(
            "{minor:0width$}",
            width = usize::from(money.decimals)
        ));
    }
    if rounded < 0.0 {
        number.insert(0, '-');
    }
    match (money.prefix, money.space) {
        (true, true) => format!("{} {}", money.symbol, number),
        (true, false) => format!("{}{}", money.symbol, number),
        (false, true) => format!("{} {}", number, money.symbol),
        (false, false) => format!("{}{}", number, money.symbol),
    }
}

/// `1234567` → `1,234,567` (or `1.234.567`). A fraction is not passed in.
fn group_digits(value: f64, separator: char) -> String {
    // Local currency amounts can reach the millions (IDR, VND), so the integer
    // part goes through u64 rather than a fixed-width format.
    let digits = if value >= 0.0 {
        format!("{}", value as u64)
    } else {
        format!("{}", value as i64)
    };
    let (sign, digits) = match digits.strip_prefix('-') {
        Some(rest) => ("-", rest.to_owned()),
        None => ("", digits),
    };
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    for (index, character) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push(separator);
        }
        grouped.push(character);
    }
    format!("{sign}{grouped}")
}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn cache_path() -> Option<PathBuf> {
    crate::pricing::cache_dir().map(|root| root.join(CACHE_FILE))
}

pub fn load_cached() -> Rates {
    let Some(path) = cache_path() else {
        return Rates::empty();
    };
    let Ok(bytes) = fs::read(path) else {
        return Rates::empty();
    };
    serde_json::from_slice::<Rates>(&bytes)
        .ok()
        .filter(|rates| !rates.is_empty())
        .unwrap_or_default()
}

fn save_cached(rates: &Rates) {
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
        .and_then(|file| serde_json::to_writer(file, rates).ok())
        .is_some()
    {
        let _ = fs::rename(temporary, path);
    }
}

fn fetch_rates() -> Option<Rates> {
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
    Rates::parse_api(&String::from_utf8(output.stdout).ok()?, now_seconds())
}

/// The rate table shared by every menu rebuild.
pub struct RateStore {
    rates: RwLock<Arc<Rates>>,
    refresh: Mutex<RefreshState>,
}

#[derive(Default)]
struct RefreshState {
    refreshing: bool,
    last_attempt: Option<Instant>,
}

impl RateStore {
    pub fn load() -> Self {
        Self {
            rates: RwLock::new(Arc::new(load_cached())),
            refresh: Mutex::new(RefreshState::default()),
        }
    }

    pub fn rates(&self) -> Arc<Rates> {
        match self.rates.read() {
            Ok(rates) => Arc::clone(&rates),
            Err(poisoned) => Arc::clone(&poisoned.into_inner()),
        }
    }

    /// Start one background download when the cached table is stale. A failed
    /// attempt waits [`RETRY_AFTER`] before the next one, so an offline machine
    /// does not spawn a download on every scan.
    pub fn refresh_if_due(self: &Arc<Self>) {
        if self.rates().is_fresh(now_seconds()) {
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
            if let Some(rates) = fetch_rates() {
                save_cached(&rates);
                if let Ok(mut slot) = store.rates.write() {
                    *slot = Arc::new(rates);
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

fn store() -> &'static Arc<RateStore> {
    static STORE: OnceLock<Arc<RateStore>> = OnceLock::new();
    STORE.get_or_init(|| Arc::new(RateStore::load()))
}

/// The table the menu draws with. Under `cargo test` this is always empty, so a
/// developer's own cache cannot change the expected cells; the conversion and
/// its formatting are covered by the tests below with an explicit table.
pub fn rates() -> Arc<Rates> {
    if cfg!(test) {
        return Arc::new(Rates::empty());
    }
    store().rates()
}

/// Called from the usage worker's refresh cycle, next to the price refresh.
pub fn refresh_if_due() {
    if cfg!(test) {
        return;
    }
    store().refresh_if_due();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Rates {
        let api = r#"{
            "result": "success",
            "time_last_update_unix": 1791000000,
            "base_code": "USD",
            "rates": {
                "USD": 1,
                "CNY": 7.2,
                "TWD": 32.4,
                "JPY": 150.5,
                "KRW": 1380.0,
                "IDR": 16000.0,
                "MYR": 4.4,
                "VND": 25000.0,
                "EUR": 0.92,
                "RUB": 92.5,
                "TRY": 34.0
            }
        }"#;
        Rates::parse_api(api, 1_791_000_001).expect("the table parses")
    }

    #[test]
    fn every_language_gets_its_own_currency() {
        let expected = [
            ("en", "USD"),
            ("zh-Hans", "CNY"),
            ("zh-Hant", "TWD"),
            ("ja", "JPY"),
            ("ko", "KRW"),
            ("id", "IDR"),
            ("ms", "MYR"),
            ("vi", "VND"),
            ("es", "EUR"),
            ("fr", "EUR"),
            ("it", "EUR"),
            ("de", "EUR"),
            ("ru", "RUB"),
            ("tr", "TRY"),
        ];
        for (locale, code) in expected {
            assert_eq!(money_for(locale).code, code, "{locale}");
            assert!(
                money_for(locale).symbol.chars().count() <= 3,
                "{locale} symbol has to fit a table cell"
            );
        }
        // An unknown language reads as Simplified Chinese, like the rest of the
        // interface.
        assert_eq!(money_for("nl"), money_for("zh-Hans"));
    }

    #[test]
    fn the_same_dollar_amount_is_written_the_way_each_language_writes_money() {
        let rates = table();
        let cases = [
            ("en", "$1,234.57"),
            ("zh-Hans", "¥8,888.88"),
            ("zh-Hant", "NT$39,999.97"),
            ("ja", "¥185,802"),
            ("ko", "₩1,703,702"),
            ("id", "Rp19.753.072"),
            ("ms", "RM5,432.09"),
            ("vi", "30.864.175 ₫"),
            ("es", "1.135,80 €"),
            ("fr", "1 135,80 €"),
            ("it", "1.135,80 €"),
            ("de", "1.135,80 €"),
            ("ru", "114 197,45 ₽"),
            ("tr", "₺41.975,28"),
        ];
        for (locale, expected) in cases {
            assert_eq!(
                format_with(locale, &rates, 1234.567, false),
                expected,
                "{locale}"
            );
        }
    }

    #[test]
    fn small_amounts_keep_their_minor_units() {
        let rates = table();
        assert_eq!(format_with("en", &rates, 0.15, false), "$0.15");
        assert_eq!(format_with("zh-Hans", &rates, 0.15, false), "¥1.08");
        assert_eq!(format_with("de", &rates, 0.15, false), "0,14 €");
        assert_eq!(format_with("ja", &rates, 0.15, false), "¥23");
        // The approximation sign stays in front of whatever follows it.
        assert_eq!(format_with("zh-Hans", &rates, 0.15, true), "≈¥1.08");
    }

    #[test]
    fn thousands_are_grouped_the_way_the_language_groups_them() {
        let rates = table();
        assert_eq!(
            format_with("en", &rates, 1234567.891, false),
            "$1,234,567.89"
        );
        assert_eq!(
            format_with("de", &rates, 1234567.891, false),
            "1.135.802,46 €"
        );
        assert_eq!(
            format_with("ru", &rates, 1234567.891, false),
            "114 197 529,92 ₽"
        );
        // The smallest amount that reaches four digits gets a separator, and
        // one just below it does not.
        assert_eq!(format_with("en", &rates, 999.999, false), "$1,000.00");
        assert_eq!(format_with("en", &rates, 999.994, false), "$999.99");
    }

    #[test]
    fn without_a_rate_table_the_row_stays_in_dollars() {
        let rates = Rates::empty();
        // English already bills in dollars, so nothing changes for it.
        assert_eq!(format_with("en", &rates, 0.15, false), "$0.15");
        // The other languages keep their recognisable `US$` and their own
        // separators rather than silently showing a converted figure.
        assert_eq!(
            format_with("zh-Hans", &rates, 1234.57, false),
            "US$1,234.57"
        );
        assert_eq!(format_with("de", &rates, 1234.57, false), "1.234,57 US$");
        assert_eq!(format_with("vi", &rates, 1234.57, false), "1.234,57 US$");
        assert_eq!(format_with("tr", &rates, 1234.57, false), "US$1.234,57");
        assert_eq!(rate_note_with("zh-Hans", &rates), None);
    }

    #[test]
    fn the_note_names_the_currency_and_the_rate_date() {
        let rates = table();
        assert_eq!(rate_note_with("en", &rates), None);
        let note = rate_note_with("zh-Hans", &rates).expect("converted");
        assert_eq!(
            note,
            i18n::text_for_locale("usage_cost_rate_note", "zh-Hans")
                .replace("{currency}", "CNY")
                .replace("{date}", &crate::pricing::date_label(1_791_000_000))
        );
        assert!(note.contains("CNY"), "{note}");
        assert!(note.contains("2026-"), "{note}");
        // A table without a stamp cannot pin the rate to a date.
        let mut undated = table();
        undated.fetched_at = 0;
        assert_eq!(rate_note_with("zh-Hans", &undated), None);
    }

    #[test]
    fn only_a_successful_answer_with_rates_becomes_a_table() {
        assert!(Rates::parse_api(r#"{"result":"error","rates":{}}"#, 7).is_none());
        assert!(Rates::parse_api(r#"{"result":"success","rates":{}}"#, 7).is_none());
        assert!(Rates::parse_api(r#"{"rates":{"CNY":7.2}}"#, 7).is_none());
        assert!(Rates::parse_api("not json", 7).is_none());
        // Bad rates are dropped rather than trusted.
        let rates = Rates::parse_api(
            r#"{"result":"success","rates":{"CNY":7.2,"JPY":0,"KRW":-1,"USD":1}}"#,
            7,
        )
        .expect("the usable rates survive");
        assert_eq!(rates.rate("CNY"), Some(7.2));
        assert_eq!(rates.rate("JPY"), None);
        assert_eq!(rates.rate("KRW"), None);
        // The base is one by definition even when the answer omits it.
        assert_eq!(rates.rate(BASE_CODE), Some(1.0));
        // No stamp on the answer falls back to the fetch time.
        assert_eq!(rates.fetched_at(), 7);
    }

    #[test]
    fn a_cached_table_expires_after_a_day() {
        let rates = table();
        let stamp = rates.fetched_at();
        assert!(rates.is_fresh(stamp));
        assert!(rates.is_fresh(stamp + CACHE_MAX_AGE - 1));
        assert!(!rates.is_fresh(stamp + CACHE_MAX_AGE));
        assert!(!Rates::empty().is_fresh(now_seconds()));
    }
}
