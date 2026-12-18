//! Token totals recomputed from each agent's own records.
//!
//! Nothing here is persisted: the numbers on the tray's usage table are derived
//! fresh from the session files the agents write. That keeps the table honest —
//! there is no second ledger that can drift from the agent's own account — and
//! makes any period cheap enough to recompute: a full history pass is well under
//! a second on a laptop-sized corpus, and every file is skipped by its
//! modification time when it cannot hold a record inside the window.
//!
//! Where a source keeps a cumulative counter (Codex's `total_token_usage`,
//! OpenCode's session rollup, DeepSeek's `tokenUsage`), the counter is treated as
//! a snapshot to difference, never as a value to add up: summing cumulative
//! records is what multiplies a session by the number of turns it wrote.
//!
//! A scan runs only when the menu needs the table (it is opened, the period
//! changes, or the table is switched on), not on a timer while nobody is
//! looking at it. Each parsed file is cached in memory and keyed by its
//! modification time and length (see [`Scanner`]). That cache holds no history
//! of its own — it is a parse cache over the source files, and discarding it
//! costs one re-read, never a wrong number.

use crate::model::RESOURCE_AGENTS;
use crate::timestamps::{epoch_millis, parse_rfc3339_millis};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime},
};
use time::{Date, OffsetDateTime, Time, UtcOffset};
use zstd::zstd_safe;

/// A single tray click (or the hover before it) arrives as several events.
/// Requests this close together share the scan the first one started.
const REQUEST_COOLDOWN: Duration = Duration::from_millis(800);

/// How long a parsed file stays in the scan cache without being used.
const CACHE_TTL: Duration = Duration::from_secs(86_400);
/// Upper bound on cached files, so a machine with years of logs cannot grow the
/// tray's memory without limit.
const CACHE_FILES: usize = 4_000;

/// Which calendar window the table covers, in local time.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    Day,
    Yesterday,
    LastSevenDays,
    Week,
    Month,
}

impl Period {
    pub const ALL: [Period; 5] = [
        Period::Day,
        Period::Yesterday,
        Period::LastSevenDays,
        Period::Week,
        Period::Month,
    ];

    /// The value stored in the config file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Yesterday => "yesterday",
            Self::LastSevenDays => "last7",
            Self::Week => "week",
            Self::Month => "month",
        }
    }

    /// Read a stored value, falling back to the day view for an unknown key.
    pub fn from_key(key: &str) -> Self {
        match key {
            "yesterday" => Self::Yesterday,
            "last7" => Self::LastSevenDays,
            "week" => Self::Week,
            "month" => Self::Month,
            _ => Self::Day,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Day => crate::i18n::text("usage_day"),
            Self::Yesterday => crate::i18n::text("usage_yesterday"),
            Self::LastSevenDays => crate::i18n::text("usage_last7"),
            Self::Week => crate::i18n::text("usage_week"),
            Self::Month => crate::i18n::text("usage_month"),
        }
    }
}

/// One agent's token counts for the window.
///
/// The four counters share one definition across agents so the columns mean the
/// same thing in every row:
///
/// * `input` — every input token, cache reads and cache writes included. Sources
///   disagree on whether their own input counter already contains the cached
///   part (Codex's does, Claude's and Pi's do not), so the scanners normalize
///   into this sum rather than exposing the raw field.
/// * `input_cached` — the share of `input` served from the prompt cache.
/// * `output` — generated tokens, reasoning included where the source reports it
///   separately. Output has no cache to hit: every output token is decoded, and
///   the caching providers all offer lives on the input side. The table therefore
///   shows the output count alone and keeps the `total/hit` shape for input.
/// * `input_cache_write` — the part of `input` written into the prompt cache.
///   It is only shown to the cost estimator; the table's rows keep their
///   four-counter shape.
/// * `cost` — a recorded amount where the agent supplies one, otherwise an
///   estimate computed from the public models.dev price catalog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct TokenCounts {
    pub input: u64,
    pub input_cached: u64,
    pub input_cache_write: u64,
    pub output: u64,
    pub cost: Option<Cost>,
}

/// Where a cost figure came from. `Mixed` only appears after totals add a
/// recorded amount and an estimate together.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CostSource {
    Recorded,
    Estimated,
    Mixed,
}

/// A dollar amount plus what the user needs to know to read it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Cost {
    pub usd: f64,
    pub source: CostSource,
    /// True when some usage with no recorded cost could not be priced from the
    /// public catalog either, so the amount is a lower bound.
    pub partial: bool,
}

impl Cost {
    pub fn recorded(usd: f64) -> Self {
        Self {
            usd,
            source: CostSource::Recorded,
            partial: false,
        }
    }

    pub fn estimated(usd: f64, partial: bool) -> Self {
        Self {
            usd,
            source: CostSource::Estimated,
            partial,
        }
    }

    pub(crate) fn join(self, other: Self) -> Self {
        Self {
            usd: self.usd + other.usd,
            source: match (self.source, other.source) {
                (CostSource::Recorded, CostSource::Recorded) => CostSource::Recorded,
                (CostSource::Estimated, CostSource::Estimated) => CostSource::Estimated,
                _ => CostSource::Mixed,
            },
            partial: self.partial || other.partial,
        }
    }
}

impl TokenCounts {
    pub(crate) fn add(&mut self, other: &Self) {
        self.input = self.input.saturating_add(other.input);
        self.input_cached = self.input_cached.saturating_add(other.input_cached);
        self.input_cache_write = self
            .input_cache_write
            .saturating_add(other.input_cache_write);
        self.output = self.output.saturating_add(other.output);
        self.cost = match (self.cost, other.cost) {
            (None, None) => None,
            (Some(left), None) => Some(left),
            (None, Some(right)) => Some(right),
            (Some(left), Some(right)) => Some(left.join(right)),
        };
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct AgentUsage {
    pub kind: &'static str,
    /// `None` when the agent has no records in the window, so the row reads as
    /// "no data" instead of a row of zeros.
    pub counts: Option<TokenCounts>,
    /// Tokens whose records had no cost, grouped by the model that produced
    /// them. The pricing pass consumes this; it is not shown in the JSON
    /// diagnostic output.
    #[serde(skip)]
    pub(crate) unpriced: BTreeMap<String, TokenCounts>,
}

/// The whole table: one row per agent in [`RESOURCE_AGENTS`] order, plus the sum.
#[derive(Clone, Debug, Serialize)]
pub struct UsageSnapshot {
    pub period: Period,
    pub agents: Vec<AgentUsage>,
    pub total: TokenCounts,
    /// True when at least one agent reported something, so the total row knows
    /// the difference between "everything is zero" and "nothing was read".
    pub has_data: bool,
    /// Set after the public price catalog was applied. Its absence means the
    /// costs above are recorded values only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pricing: Option<crate::pricing::PriceInfo>,
}

impl UsageSnapshot {
    pub fn empty(period: Period) -> Self {
        Self {
            period,
            agents: RESOURCE_AGENTS
                .iter()
                .map(|kind| AgentUsage {
                    kind,
                    counts: None,
                    unpriced: BTreeMap::new(),
                })
                .collect(),
            total: TokenCounts::default(),
            has_data: false,
            pricing: None,
        }
    }
}

/// Where each agent keeps its records. Injected so the scanners can be tested
/// against a temporary tree instead of the user's home directory.
#[derive(Clone, Debug)]
pub struct Roots {
    pub claude: PathBuf,
    pub codex: PathBuf,
    pub opencode: PathBuf,
    pub pi: PathBuf,
    /// The projection cache, used only when the original event logs are
    /// unavailable (old harness versions, or no `zstd` to read them).
    pub deepseek: PathBuf,
    /// The harness's own `session.v4.jsonl.zstd` event logs.
    pub deepseek_sessions: PathBuf,
    pub gemini: PathBuf,
    pub grok: PathBuf,
    pub cursor_desktop: PathBuf,
}

impl Roots {
    pub fn from_home(home: &Path) -> Self {
        Self {
            claude: home.join(".claude/projects"),
            codex: home.join(".codex/sessions"),
            opencode: home.join(".local/share/opencode/opencode.db"),
            pi: home.join(".pi/agent/sessions"),
            deepseek: home.join(".dsh/storages/session_projcache/sessions"),
            deepseek_sessions: home.join(".dsh/sessions"),
            gemini: home.join(".gemini/tmp"),
            grok: home.join(".grok/sessions"),
            cursor_desktop: cursor_desktop_db(home),
        }
    }

    pub fn system() -> Option<Self> {
        let home = dirs::home_dir()?;
        let mut roots = Self::from_home(&home);
        // Cursor's user directory is the platform config directory, which can
        // differ from `~/.config` when `XDG_CONFIG_HOME` is set on Linux.
        if let Some(config) = dirs::config_dir() {
            roots.cursor_desktop = config
                .join("Cursor")
                .join("User")
                .join("globalStorage")
                .join("state.vscdb");
        }
        // The desktop application can be pointed at another profile, and this
        // resolver already honours `DSH_HOME`.
        if let Some(projection) = crate::deepseek_desktop::session_cache_root() {
            roots.deepseek = projection;
        }
        if let Some(logs) = crate::deepseek_desktop::session_logs_root() {
            roots.deepseek_sessions = logs;
        }
        // Gemini CLI and Grok both honour a home override; read the same
        // directories their sessions were written under.
        if let Some(env) = std::env::var_os("GEMINI_CLI_HOME") {
            roots.gemini = PathBuf::from(env).join(".gemini/tmp");
        }
        if let Some(env) = std::env::var_os("GROK_HOME") {
            roots.grok = PathBuf::from(env).join("sessions");
        }
        if let Some(env) = std::env::var_os("CURSOR_DESKTOP_USER_DIR") {
            roots.cursor_desktop = PathBuf::from(env).join("globalStorage/state.vscdb");
        }
        Some(roots)
    }
}

#[cfg(target_os = "macos")]
fn cursor_user_dir(home: &Path) -> PathBuf {
    home.join("Library/Application Support/Cursor/User")
}

#[cfg(target_os = "windows")]
fn cursor_user_dir(home: &Path) -> PathBuf {
    home.join("AppData/Roaming/Cursor/User")
}

#[cfg(target_os = "linux")]
fn cursor_user_dir(home: &Path) -> PathBuf {
    home.join(".config/Cursor/User")
}

fn cursor_desktop_db(home: &Path) -> PathBuf {
    cursor_user_dir(home)
        .join("globalStorage")
        .join("state.vscdb")
}

/// One-shot scan, as `--diagnose-usage` needs it.
pub fn scan(period: Period) -> UsageSnapshot {
    match Roots::system() {
        Some(roots) => {
            let mut snapshot = Scanner::new().scan(&roots, period, SystemTime::now());
            let book = crate::pricing::load_cached();
            crate::pricing::apply_pricing(&mut snapshot, &book);
            snapshot
        }
        None => UsageSnapshot::empty(period),
    }
}

/// Start of the window in epoch milliseconds, in local time.
pub fn window_start(period: Period, now: SystemTime) -> i64 {
    let now = OffsetDateTime::from_unix_timestamp_nanos(epoch_millis(now) as i128 * 1_000_000)
        .unwrap_or(OffsetDateTime::UNIX_EPOCH);
    let offset = UtcOffset::local_offset_at(now).unwrap_or(UtcOffset::UTC);
    let boundary = boundary_at(period, now, offset);
    // A DST change between local midnight and "now" moves the boundary by an
    // hour, so the offset is resolved once more at the boundary itself.
    let midnight = OffsetDateTime::from_unix_timestamp_nanos(boundary as i128 * 1_000_000).ok();
    match midnight.map(UtcOffset::local_offset_at) {
        Some(Ok(boundary_offset)) if boundary_offset != offset => {
            boundary_at(period, now, boundary_offset)
        }
        _ => boundary,
    }
}

/// Inclusive bounds of a window: first and last milliseconds it covers.
///
/// Every period except yesterday ends at `now`. Yesterday is a complete local
/// calendar day, so it ends one millisecond before today's local midnight.
pub fn window_bounds(period: Period, now: SystemTime) -> (i64, i64) {
    let start = window_start(period, now);
    let end = match period {
        Period::Yesterday => window_start(Period::Day, now).saturating_sub(1),
        _ => epoch_millis(now),
    };
    (start, end)
}

/// The boundary for an explicit offset. Kept free of system-timezone lookups so
/// the tests below do not depend on the machine the suite runs on.
fn boundary_at(period: Period, now: OffsetDateTime, offset: UtcOffset) -> i64 {
    let local = now.to_offset(offset);
    let mut date = local.date();
    match period {
        Period::Day => {}
        Period::Yesterday => {
            if let Some(previous) = date.previous_day() {
                date = previous;
            }
        }
        Period::LastSevenDays => {
            // Seven calendar days including today, so the window starts six
            // midnights before today's.
            for _ in 0..6 {
                match date.previous_day() {
                    Some(previous) => date = previous,
                    None => break,
                }
            }
        }
        Period::Week => {
            // Weeks start on Monday, matching the calendar the menu's other
            // ranges already follow.
            for _ in 0..date.weekday().number_days_from_monday() {
                match date.previous_day() {
                    Some(previous) => date = previous,
                    None => break,
                }
            }
        }
        Period::Month => {
            if let Ok(first) = Date::from_calendar_date(local.year(), local.month(), 1) {
                date = first;
            }
        }
    }
    date.with_time(Time::MIDNIGHT)
        .assume_offset(offset)
        .unix_timestamp()
        * 1_000
}

/// A scan that keeps its parsed files between calls.
///
/// Every window this table offers starts at local midnight, so each file is
/// reduced to one bucket per local day and the window is a bucket filter. A
/// file that has not changed since the previous scan is then free — one `stat`
/// instead of one parse — which keeps an on-demand refresh cheap on a machine
/// with hundreds of megabytes of logs.
#[derive(Default)]
pub struct Scanner {
    files: HashMap<PathBuf, CachedFile>,
    last_prune: Option<Instant>,
}

struct CachedFile {
    modified: Option<SystemTime>,
    length: u64,
    bucket: Bucket,
    used: Instant,
    /// DeepSeek event logs are appended as complete zstd frames. Their state
    /// remembers how far the compressed file was consumed so the next scan
    /// decodes only the frames written since; other formats stay `None`.
    deepseek: Option<DeepSeekLogState>,
}

/// Identity of the file an incremental offset belongs to. A replaced file can
/// reuse the same path (and a rewritten one can keep its inode), so size and
/// the consumed prefix both take part in deciding whether a continuation is
/// safe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileIdentity {
    device: u64,
    file: u64,
}

#[cfg(unix)]
fn file_identity(file: &fs::File) -> Option<FileIdentity> {
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata().ok()?;
    Some(FileIdentity {
        device: metadata.dev(),
        file: metadata.ino(),
    })
}

#[cfg(windows)]
fn file_identity(file: &fs::File) -> Option<FileIdentity> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };

    let mut information = BY_HANDLE_FILE_INFORMATION::default();
    // The stable Windows metadata API does not expose the file index; the
    // handle-based call is what gives an incremental reader a reliable
    // replacement identity (volume serial + 64-bit file index).
    unsafe {
        GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut information).ok()?;
    }
    Some(FileIdentity {
        device: u64::from(information.dwVolumeSerialNumber),
        file: (u64::from(information.nFileIndexHigh) << 32)
            | u64::from(information.nFileIndexLow),
    })
}

#[cfg(not(any(unix, windows)))]
fn file_identity(_file: &fs::File) -> Option<FileIdentity> {
    None
}

/// Incremental parse state for one DeepSeek `session*.jsonl.zstd`.
#[derive(Default)]
struct DeepSeekLogState {
    identity: Option<FileIdentity>,
    /// Compressed bytes consumed, always ending at a complete zstd frame.
    offset: u64,
    /// The last few consumed compressed bytes: catches an in-place rewrite that
    /// kept both the inode and a long-enough size.
    anchor: Vec<u8>,
    /// A JSONL line split across frame boundaries (or the last read ending
    /// before the writer finished the line).
    pending: Vec<u8>,
    /// Every `seq` already counted, kept across incremental reads because a
    /// later frame can replay an earlier event.
    seen: HashSet<u64>,
    /// Complete frames decoded since the state was last reset. A frame already
    /// read must not appear here again on the next unchanged scan.
    #[cfg(test)]
    decoded_frames: u64,
}

impl Scanner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scan(&mut self, roots: &Roots, period: Period, now: SystemTime) -> UsageSnapshot {
        let (start, end) = window_bounds(period, now);
        let mut offsets = Offsets::default();
        let start_day = offsets.day(start);
        let last_day = offsets.day(end);
        let per_agent = [
            self.jsonl_totals(
                Kind::Claude,
                &roots.claude,
                start,
                start_day,
                last_day,
                &mut offsets,
            ),
            self.jsonl_totals(
                Kind::Codex,
                &roots.codex,
                start,
                start_day,
                last_day,
                &mut offsets,
            ),
            opencode(&roots.opencode, start, end),
            self.deepseek_totals(
                &roots.deepseek_sessions,
                &roots.deepseek,
                start,
                end,
                start_day,
                last_day,
                &mut offsets,
            ),
            self.jsonl_totals(
                Kind::Pi,
                &roots.pi,
                start,
                start_day,
                last_day,
                &mut offsets,
            ),
            self.gemini_totals(&roots.gemini, start, start_day, last_day, &mut offsets),
            self.jsonl_totals(
                Kind::Grok,
                &roots.grok,
                start,
                start_day,
                last_day,
                &mut offsets,
            ),
            self.cursor_desktop_totals(
                &roots.cursor_desktop,
                start,
                start_day,
                last_day,
                &mut offsets,
            ),
        ];
        self.prune();
        let mut snapshot = UsageSnapshot::empty(period);
        for (agent, totals) in snapshot.agents.iter_mut().zip(per_agent) {
            if totals.records > 0 {
                agent.counts = Some(totals.counts);
                agent.unpriced = totals.unpriced;
                snapshot.total.add(&totals.counts);
                snapshot.has_data = true;
            }
        }
        snapshot
    }

    fn jsonl_totals(
        &mut self,
        kind: Kind,
        root: &Path,
        start: i64,
        start_day: i32,
        last_day: i32,
        offsets: &mut Offsets,
    ) -> Totals {
        let mut totals = Totals::default();
        for file in jsonl_files(root, 6) {
            if !touched_since(&file, start) {
                continue;
            }
            let (records, counts, unpriced) = self
                .bucket(kind, &file, offsets)
                .between(start_day, last_day);
            totals.add(&Totals::from_parts(records, counts, unpriced));
        }
        totals
    }

    /// Gemini's session tree is `<tmp>/<project>/chats/session-*.json[l]`.
    /// Legacy sessions are one whole `.json` object rather than JSONL, so this
    /// walks the tree instead of reusing [`jsonl_files`].
    /// The Cursor IDE keeps every Composer in one global database, so this is
    /// a single-file scan rather than a tree walk.
    fn cursor_desktop_totals(
        &mut self,
        path: &Path,
        start: i64,
        start_day: i32,
        last_day: i32,
        offsets: &mut Offsets,
    ) -> Totals {
        if !path.is_file() || !touched_since(path, start) {
            return Totals::default();
        }
        let (records, counts, unpriced) = self
            .bucket(Kind::CursorDesktop, path, offsets)
            .between(start_day, last_day);
        Totals::from_parts(records, counts, unpriced)
    }

    /// DeepSeek Harness attributes usage by the timestamp of each event, the
    /// same way every other agent does, reading the harness's own compressed
    /// event logs. The projection cache only carries a per-conversation cumulative
    /// total and was last active at the end, so it is the fallback for an old
    /// profile without event logs — not the preferred source.
    fn deepseek_totals(
        &mut self,
        sessions: &Path,
        projection: &Path,
        start: i64,
        end: i64,
        start_day: i32,
        last_day: i32,
        offsets: &mut Offsets,
    ) -> Totals {
        if let Some(totals) =
            self.deepseek_event_totals(sessions, start, start_day, last_day, offsets)
        {
            return totals;
        }
        deepseek(projection, start, end)
    }

    /// `Some` when the event logs can be read at all (directory present, at
    /// least one log); `None` hands the scan to the projection. A log is
    /// appended as complete zstd frames, so each scan decodes only the frames
    /// that appeared since the previous one.
    fn deepseek_event_totals(
        &mut self,
        root: &Path,
        start: i64,
        start_day: i32,
        last_day: i32,
        offsets: &mut Offsets,
    ) -> Option<Totals> {
        if !root.is_dir() {
            return None;
        }
        let files = deepseek_session_files(root);
        if files.is_empty() {
            return None;
        }
        let mut totals = Totals::default();
        for file in files {
            if !touched_since(&file, start) {
                continue;
            }
            let (records, counts, unpriced) = self
                .deepseek_bucket(&file, offsets)
                .between(start_day, last_day);
            totals.add(&Totals::from_parts(records, counts, unpriced));
        }
        Some(totals)
    }

    fn gemini_totals(
        &mut self,
        root: &Path,
        start: i64,
        start_day: i32,
        last_day: i32,
        offsets: &mut Offsets,
    ) -> Totals {
        let mut totals = Totals::default();
        for file in gemini_files(root) {
            if !touched_since(&file, start) {
                continue;
            }
            let (records, counts, unpriced) = self
                .bucket(Kind::Gemini, &file, offsets)
                .between(start_day, last_day);
            totals.add(&Totals::from_parts(records, counts, unpriced));
        }
        totals
    }

    /// The parse of one file, reused while its modification time and length are
    /// unchanged. A growing log is re-parsed rather than continued: the tail of
    /// a live rollout is a few megabytes, and a wrong continuation would be
    /// indistinguishable from a correct number.
    fn bucket(&mut self, kind: Kind, path: &Path, offsets: &mut Offsets) -> &Bucket {
        let metadata = path.metadata().ok();
        let modified = metadata.as_ref().and_then(|value| value.modified().ok());
        let length = metadata.as_ref().map(|value| value.len()).unwrap_or(0);
        let cached = self
            .files
            .get(path)
            .is_some_and(|cached| cached.length == length && cached.modified == modified);
        if !cached {
            let bucket = parse_file(kind, path, offsets);
            self.files.insert(
                path.to_owned(),
                CachedFile {
                    modified,
                    length,
                    bucket,
                    used: Instant::now(),
                    deepseek: None,
                },
            );
        }
        let cached = self.files.get_mut(path).expect("cached file");
        cached.used = Instant::now();
        &cached.bucket
    }

    /// The DeepSeek event log is append-only in complete zstd frames. Keep the
    /// bucket built from the frames already seen (plus the dedupe set and an
    /// unfinished line), then decode only the frames the file gained since the
    /// previous scan. A replaced or rewritten file loses the anchor and is
    /// parsed from the start instead.
    fn deepseek_bucket(&mut self, path: &Path, offsets: &mut Offsets) -> &Bucket {
        let observed = path.metadata().ok();
        let observed_modified = observed.as_ref().and_then(|value| value.modified().ok());
        let observed_length = observed.as_ref().map(|value| value.len()).unwrap_or(0);
        let cache_hit = self.files.get(path).is_some_and(|cached| {
            cached.deepseek.is_some()
                && cached.length == observed_length
                && cached.modified == observed_modified
        });
        if cache_hit {
            let cached = self.files.get_mut(path).expect("cached file");
            cached.used = Instant::now();
            return &cached.bucket;
        }

        // Take the entry out while reading so the map is not borrowed.
        let mut cached = self.files.remove(path).unwrap_or_else(|| CachedFile {
            modified: observed_modified,
            length: 0,
            bucket: Bucket::default(),
            used: Instant::now(),
            deepseek: Some(DeepSeekLogState::default()),
        });
        let mut state = cached.deepseek.take().unwrap_or_default();

        // Metadata from the opened handle belongs to the bytes that handle
        // reads; a separate stat could race an append or a replacement.
        let mut file = fs::File::open(path).ok();
        let metadata = file.as_ref().and_then(|file| file.metadata().ok());
        let modified = metadata.as_ref().and_then(|meta| meta.modified().ok());
        let length = metadata.as_ref().map(|meta| meta.len()).unwrap_or(0);
        let identity = file.as_ref().and_then(file_identity);

        // A different file, a truncated file, or a changed prefix invalidates
        // every accumulated bucket and starts the parse over.
        let mut resume = file.is_some()
            && identity.is_some()
            && state.identity == identity
            && length >= state.offset;
        if resume {
            let anchor = &state.anchor;
            if !anchor.is_empty() {
                let anchor_start = state.offset.saturating_sub(anchor.len() as u64);
                let mut stored = vec![0u8; anchor.len()];
                resume = file.as_mut().is_some_and(|file| {
                    file.seek(SeekFrom::Start(anchor_start)).is_ok()
                        && file.read_exact(&mut stored).is_ok()
                        && stored == *anchor
                });
            }
        }
        if !resume {
            state = DeepSeekLogState {
                identity,
                ..DeepSeekLogState::default()
            };
            cached.bucket = Bucket::default();
        }

        if let Some(file) = file.as_mut() {
            let start = if resume { state.offset } else { 0 };
            if file.seek(SeekFrom::Start(start)).is_ok() {
                // Never read past the length this handle's metadata reported:
                // bytes appended during the read are picked up next scan, with
                // a matching cached length rather than an implicit rewind.
                read_deepseek_frames(file, start, length, &mut state, &mut cached.bucket, offsets);
            }
        }

        state.identity = identity;
        cached.modified = modified;
        cached.length = length;
        cached.used = Instant::now();
        cached.deepseek = Some(state);
        self.files.insert(path.to_owned(), cached);
        &self.files.get(path).expect("cached file").bucket
    }

    fn prune(&mut self) {
        if self
            .last_prune
            .is_some_and(|at| at.elapsed() < Duration::from_secs(600))
        {
            return;
        }
        self.last_prune = Some(Instant::now());
        self.files
            .retain(|path, cached| path.is_file() && cached.used.elapsed() < CACHE_TTL);
        while self.files.len() > CACHE_FILES {
            let oldest = self
                .files
                .iter()
                .min_by_key(|(_, cached)| cached.used)
                .map(|(path, _)| path.clone());
            match oldest {
                Some(path) => {
                    self.files.remove(&path);
                }
                None => break,
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Claude,
    Codex,
    Pi,
    Gemini,
    Grok,
    CursorDesktop,
}

/// Records of one file, grouped by local day.
#[derive(Default)]
struct Bucket {
    days: BTreeMap<i32, DayBucket>,
}

#[derive(Default)]
struct DayBucket {
    records: u64,
    counts: TokenCounts,
    /// Tokens without a recorded cost, grouped by the model that produced
    /// them.  Deliberately kept apart from `counts`: the pricing pass adds an
    /// estimate without double-counting the amount the agent already reported.
    unpriced: BTreeMap<String, TokenCounts>,
}

impl Bucket {
    /// Add one response. `model` is only needed when the record has no cost of
    /// its own; the model is otherwise free to be None.
    fn push(&mut self, at: i64, counts: TokenCounts, model: Option<&str>, offsets: &mut Offsets) {
        let day = self.days.entry(offsets.day(at)).or_default();
        day.records += 1;
        day.counts.add(&counts);
        if counts.cost.is_none() && (counts.input > 0 || counts.output > 0) {
            let key = model
                .map(str::trim)
                .filter(|model| !model.is_empty())
                .unwrap_or_default()
                .to_owned();
            day.unpriced.entry(key).or_default().add(&counts);
        }
    }

    /// Everything inside the inclusive day range, and how many records that was.
    fn between(
        &self,
        first_day: i32,
        last_day: i32,
    ) -> (u64, TokenCounts, BTreeMap<String, TokenCounts>) {
        let mut records = 0;
        let mut counts = TokenCounts::default();
        let mut unpriced: BTreeMap<String, TokenCounts> = BTreeMap::new();
        for day in self.days.range(first_day..=last_day).map(|(_, day)| day) {
            records += day.records;
            counts.add(&day.counts);
            for (model, tokens) in &day.unpriced {
                unpriced.entry(model.clone()).or_default().add(tokens);
            }
        }
        (records, counts, unpriced)
    }
}

#[derive(Clone, Debug, Default)]
struct Totals {
    counts: TokenCounts,
    records: u64,
    unpriced: BTreeMap<String, TokenCounts>,
}

impl Totals {
    fn add(&mut self, other: &Self) {
        self.counts.add(&other.counts);
        self.records += other.records;
        for (model, tokens) in &other.unpriced {
            self.unpriced.entry(model.clone()).or_default().add(tokens);
        }
    }

    fn from_parts(
        records: u64,
        counts: TokenCounts,
        unpriced: BTreeMap<String, TokenCounts>,
    ) -> Self {
        Self {
            counts,
            records,
            unpriced,
        }
    }
}

/// Local UTC offsets, resolved once per hour of record time. A per-record call
/// would be one system call per token event; a per-file call would misplace the
/// day of anything a DST change sits between.
#[derive(Default)]
struct Offsets {
    by_hour: HashMap<i64, i64>,
    /// A fixed offset for the tests: the day buckets they assert on must not
    /// move with the timezone of the machine running the suite.
    #[cfg(test)]
    fixed: Option<i64>,
}

impl Offsets {
    #[cfg(test)]
    fn fixed(seconds: i32) -> Self {
        Self {
            by_hour: HashMap::new(),
            fixed: Some(i64::from(seconds) * 1_000),
        }
    }

    fn millis(&mut self, at: i64) -> i64 {
        #[cfg(test)]
        if let Some(fixed) = self.fixed {
            return fixed;
        }
        let hour = at.div_euclid(3_600_000);
        *self.by_hour.entry(hour).or_insert_with(|| {
            OffsetDateTime::from_unix_timestamp_nanos(at as i128 * 1_000_000)
                .ok()
                .and_then(|moment| UtcOffset::local_offset_at(moment).ok())
                .map(|offset| i64::from(offset.whole_seconds()) * 1_000)
                .unwrap_or(0)
        })
    }

    /// Days since the Unix epoch in local time, which is the bucket key every
    /// window boundary in this module can be compared against.
    fn day(&mut self, at: i64) -> i32 {
        let offset = self.millis(at);
        (at.saturating_add(offset).div_euclid(86_400_000)) as i32
    }
}

fn parse_file(kind: Kind, path: &Path, offsets: &mut Offsets) -> Bucket {
    match kind {
        Kind::Claude => claude_file(path, offsets),
        Kind::Codex => codex_file(path, offsets),
        Kind::Pi => pi_file(path, offsets),
        Kind::Gemini => gemini_file(path, offsets),
        Kind::Grok => grok_file(path, offsets),
        Kind::CursorDesktop => cursor_desktop_file(path, offsets),
    }
}

/// Claude Code: one `usage` block per assistant message in the transcript.
///
/// The same message is written two or three times (a streaming update and the
/// final record share an id), so the parse de-duplicates by message id before
/// anything is added up.
fn claude_file(path: &Path, offsets: &mut Offsets) -> Bucket {
    let mut bucket = Bucket::default();
    let mut seen = HashSet::new();
    for value in jsonl(path) {
        if value["type"] != "assistant" {
            continue;
        }
        let Some(at) = value["timestamp"].as_str().and_then(parse_rfc3339_millis) else {
            continue;
        };
        let Some(usage) = value["message"].get("usage") else {
            continue;
        };
        let id = value["message"]["id"]
            .as_str()
            .or_else(|| value["uuid"].as_str())
            .map(str::to_owned);
        if let Some(id) = id {
            if !seen.insert(id) {
                continue;
            }
        }
        let cached = u64_of(usage, "cache_read_input_tokens");
        let cache_write = u64_of(usage, "cache_creation_input_tokens");
        bucket.push(
            at,
            TokenCounts {
                input: u64_of(usage, "input_tokens")
                    .saturating_add(cache_write)
                    .saturating_add(cached),
                input_cached: cached,
                input_cache_write: cache_write,
                output: u64_of(usage, "output_tokens"),
                cost: None,
            },
            value["message"]["model"].as_str(),
            offsets,
        );
    }
    bucket
}

/// Codex: `token_count` events carry a cumulative usage for the thread, so the
/// table is built from the difference between consecutive events. Deltas that
/// fall before the window are consumed silently, which is what keeps a thread
/// opened last week from reporting its whole history as today's usage.
fn codex_file(path: &Path, offsets: &mut Offsets) -> Bucket {
    let mut bucket = Bucket::default();
    let mut previous: Option<TokenCounts> = None;
    let mut model: Option<String> = None;
    for value in jsonl(path) {
        if value["type"] == "turn_context" {
            if let Some(found) = value["payload"]["model"]
                .as_str()
                .filter(|model| !model.is_empty())
            {
                model = Some(found.to_owned());
            }
            continue;
        }
        if value["type"] != "event_msg" || value["payload"]["type"] != "token_count" {
            continue;
        }
        let info = &value["payload"]["info"];
        let Some(usage) = info.get("total_token_usage") else {
            continue;
        };
        let current = TokenCounts {
            input: u64_of(usage, "input_tokens"),
            input_cached: u64_of(usage, "cached_input_tokens"),
            input_cache_write: 0,
            output: u64_of(usage, "output_tokens"),
            cost: None,
        };
        let delta = match previous {
            // A resumed thread can open its file with the thread's accumulated
            // total, so taking the first cumulative value as the first turn
            // would pour the whole history into that day. The per-turn counter
            // carries this turn alone, which is the most the file can own.
            None => {
                let last_turn = TokenCounts {
                    input: u64_of(&info["last_token_usage"], "input_tokens"),
                    input_cached: u64_of(&info["last_token_usage"], "cached_input_tokens"),
                    input_cache_write: 0,
                    output: u64_of(&info["last_token_usage"], "output_tokens"),
                    cost: None,
                };
                if last_turn.input == 0 && last_turn.output == 0 {
                    current
                } else {
                    TokenCounts {
                        input: current.input.min(last_turn.input),
                        input_cached: current.input_cached.min(last_turn.input_cached),
                        input_cache_write: 0,
                        output: current.output.min(last_turn.output),
                        cost: None,
                    }
                }
            }
            Some(previous) => TokenCounts {
                input: current.input.saturating_sub(previous.input),
                input_cached: current.input_cached.saturating_sub(previous.input_cached),
                input_cache_write: 0,
                output: current.output.saturating_sub(previous.output),
                cost: None,
            },
        };
        previous = Some(current);
        let Some(at) = value["timestamp"].as_str().and_then(parse_rfc3339_millis) else {
            continue;
        };
        bucket.push(at, delta, model.as_deref(), offsets);
    }
    bucket
}

/// Pi: one usage block per assistant message, with a millisecond timestamp, a
/// response id for de-duplication and the cost Pi itself computed.
fn pi_file(path: &Path, offsets: &mut Offsets) -> Bucket {
    let mut bucket = Bucket::default();
    let mut seen = HashSet::new();
    for value in jsonl(path) {
        if value["type"] != "message" {
            continue;
        }
        let message = &value["message"];
        if message["role"] != "assistant" {
            continue;
        }
        let Some(at) = message["timestamp"].as_i64() else {
            continue;
        };
        let Some(usage) = message.get("usage") else {
            continue;
        };
        if let Some(id) = message["responseId"].as_str() {
            if !seen.insert(id.to_owned()) {
                continue;
            }
        }
        let cached = u64_of(usage, "cacheRead");
        let cache_write = u64_of(usage, "cacheWrite");
        bucket.push(
            at,
            TokenCounts {
                input: u64_of(usage, "input")
                    .saturating_add(cache_write)
                    .saturating_add(cached),
                input_cached: cached,
                input_cache_write: cache_write,
                output: u64_of(usage, "output"),
                cost: pi_recorded_cost(usage),
            },
            message["model"].as_str(),
            offsets,
        );
    }
    bucket
}

/// Pi writes the cost it computed itself, and falls back to `total: 0` when its
/// own price table does not know the model. That zero is not a price: keeping
/// it would show the response as free and keep it out of the models.dev
/// estimate. Only a positive amount — or a zero the provider itself supplied —
/// counts as recorded.
fn pi_recorded_cost(usage: &serde_json::Value) -> Option<Cost> {
    let total = usage["cost"]["total"].as_f64()?;
    let from_provider = usage["cost"]["totalFromProvider"]
        .as_bool()
        .unwrap_or(false);
    (total > 0.0 || from_provider).then(|| Cost::recorded(total))
}

/// Gemini: one token summary per model response. The append-only format can
/// write the same message again as its metadata grows, but the session reader
/// already keeps the last record per id, so each response is counted once.
///
/// `input` is the prompt count and the tool-use prompt count; `cached` is the
/// cached share of that input. Thinking is output for the same reason it is for
/// Pi and OpenCode: the API reports it beside the candidate tokens.
fn gemini_file(path: &Path, offsets: &mut Offsets) -> Bucket {
    let mut bucket = Bucket::default();
    for record in crate::gemini::usage_records(path) {
        bucket.push(
            record.at,
            TokenCounts {
                input: record.input,
                input_cached: record.input_cached,
                input_cache_write: 0,
                output: record.output,
                cost: None,
            },
            record.model.as_deref(),
            offsets,
        );
    }
    bucket
}

/// Grok: `turn_completed` updates carry the provider-recorded usage of the
/// whole turn. A turn is re-emitted while it runs, so the last record for a
/// prompt id is the one that counts; `turn_usage_records` does that
/// de-duplication before the day buckets are built.
fn grok_file(path: &Path, offsets: &mut Offsets) -> Bucket {
    // Only the ACP update stream carries `turn_completed`; skipping the sibling
    // `chat_history.jsonl`/`rewind_points.jsonl` avoids parsing files that can
    // never contribute.
    if path.file_name().and_then(|name| name.to_str()) != Some("updates.jsonl") {
        return Bucket::default();
    }
    let mut bucket = Bucket::default();
    for record in crate::grok::turn_usage_records(path) {
        bucket.push(
            record.at,
            TokenCounts {
                input: record.input,
                input_cached: record.input_cached,
                input_cache_write: record.input_cache_write,
                output: record.output,
                cost: record.cost.map(Cost::recorded),
            },
            None,
            offsets,
        );
    }
    bucket
}

/// The session files of every Gemini project, including the subagent sessions
/// nested one directory down (`chats/<parent>/<child>.jsonl`). Their tokens are
/// billed separately, so the usage table counts them too; only the main files
/// are candidates for a row.
fn gemini_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Ok(projects) = fs::read_dir(root) else {
        return files;
    };
    for project in projects.flatten() {
        collect_gemini_sessions(&project.path().join("chats"), 2, true, &mut files);
    }
    files
}

fn collect_gemini_sessions(
    directory: &Path,
    depth: usize,
    top_level: bool,
    files: &mut Vec<PathBuf>,
) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_gemini_sessions(&path, depth - 1, false, files);
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        // Main sessions are named `session-*`; a subagent child is named after
        // its session id inside the parent's directory.
        if top_level && !name.starts_with("session-") {
            continue;
        }
        if matches!(
            path.extension().and_then(|ext| ext.to_str()),
            Some("json" | "jsonl")
        ) {
            files.push(path);
        }
    }
}

/// Cursor IDE: one token count per assistant bubble, with the bubble's own
/// timestamp. The CLI's separate `~/.cursor/chats` store records no usage.
fn cursor_desktop_file(path: &Path, offsets: &mut Offsets) -> Bucket {
    let mut bucket = Bucket::default();
    for record in crate::cursor_desktop::usage_records(path) {
        bucket.push(
            record.at,
            TokenCounts {
                input: record.input,
                input_cached: record.input_cached,
                input_cache_write: 0,
                output: record.output,
                cost: None,
            },
            record.model.as_deref(),
            offsets,
        );
    }
    bucket
}

/// OpenCode keeps every message in its database, one row per API response, with
/// per-response tokens and the real cost. That makes the period exact — and the
/// database index makes the whole table a single query, so no cache is needed.
fn opencode(database: &Path, start: i64, end: i64) -> Totals {
    let Ok(connection) = Connection::open_with_flags(
        database,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return Totals::default();
    };
    let _ = connection.busy_timeout(Duration::from_millis(250));
    let mut statement = match connection.prepare(OPENCODE_SQL) {
        Ok(statement) => statement,
        Err(_) => return Totals::default(),
    };
    let row = statement.query_row([start, end], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, i64>(4)?,
            row.get::<_, f64>(5)?,
        ))
    });
    let Ok((records, input, cache_read, cache_write, output, cost)) = row else {
        return Totals::default();
    };
    let mut totals = Totals::default();
    if records > 0 {
        totals.records = records as u64;
        totals.counts = TokenCounts {
            input: (input.max(0) as u64)
                .saturating_add(cache_read.max(0) as u64)
                .saturating_add(cache_write.max(0) as u64),
            input_cached: cache_read.max(0) as u64,
            input_cache_write: cache_write.max(0) as u64,
            output: output.max(0) as u64,
            cost: Some(Cost::recorded(cost)),
        };
    }
    totals
}

/// `tokens.input` is the uncached prompt, `cache.read`/`cache.write` are the
/// cached shares, and `cost` is what OpenCode charged for the response.
///
/// `tokens.reasoning` is counted as output: OpenCode reports it beside
/// `tokens.output` instead of inside it (its `tokens.total` sums both), so the
/// row would otherwise undercount every reasoning response against the other
/// agents, whose output counters already contain their reasoning tokens.
const OPENCODE_SQL: &str = r#"
SELECT
  count(*),
  coalesce(sum(json_extract(data, '$.tokens.input')), 0),
  coalesce(sum(json_extract(data, '$.tokens.cache.read')), 0),
  coalesce(sum(json_extract(data, '$.tokens.cache.write')), 0),
  coalesce(sum(
    coalesce(json_extract(data, '$.tokens.output'), 0)
    + coalesce(json_extract(data, '$.tokens.reasoning'), 0)
  ), 0),
  coalesce(sum(json_extract(data, '$.cost')), 0)
FROM message
WHERE time_created >= ?1 AND time_created <= ?2
  AND json_extract(data, '$.role') = 'assistant'
"#;

/// Every `session.v4.jsonl.zstd` (older versions `session.jsonl.zstd`) under
/// the harness's sessions tree: `<root>/<project>/<session>/<file>`. Seeded and
/// subagent conversations live in the same tree and are billed separately, so
/// they count too.
fn deepseek_session_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_deepseek_sessions(root, 3, &mut files);
    files
}

fn collect_deepseek_sessions(directory: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_deepseek_sessions(&path, depth - 1, files);
            continue;
        }
        if matches!(
            path.file_name().and_then(|name| name.to_str()),
            Some("session.v4.jsonl.zstd" | "session.jsonl.zstd")
        ) {
            files.push(path);
        }
    }
}

impl DeepSeekLogState {
    /// Add newly decoded JSONL bytes. Complete lines are handled now; a tail
    /// without its newline stays for the next frame, because a frame boundary
    /// is not necessarily a line boundary.
    fn feed(&mut self, bytes: &[u8], bucket: &mut Bucket, offsets: &mut Offsets) {
        if bytes.is_empty() {
            return;
        }
        // The common case is a frame ending on a line boundary: parse its
        // complete lines straight from the decoder's buffer without copying
        // the whole frame through `pending` first.
        if self.pending.is_empty() {
            let mut cursor = 0;
            while let Some(relative) = bytes[cursor..].iter().position(|byte| *byte == b'\n') {
                let end = cursor + relative;
                deepseek_event_line(&bytes[cursor..end], &mut self.seen, bucket, offsets);
                cursor = end + 1;
            }
            if cursor < bytes.len() {
                self.pending.extend_from_slice(&bytes[cursor..]);
            }
            return;
        }
        self.pending.extend_from_slice(bytes);
        let mut cursor = 0;
        while let Some(relative) = self.pending[cursor..]
            .iter()
            .position(|byte| *byte == b'\n')
        {
            let end = cursor + relative;
            deepseek_event_line(&self.pending[cursor..end], &mut self.seen, bucket, offsets);
            cursor = end + 1;
        }
        if cursor == self.pending.len() {
            self.pending.clear();
        } else if cursor > 0 {
            self.pending.drain(..cursor);
        }
    }
}

/// Keep the last eight consumed compressed bytes as a rewrite guard. Eight
/// bytes are enough to catch an unrelated rewrite and small enough that
/// remembering them costs nothing.
fn keep_tail(tail: &mut Vec<u8>, bytes: &[u8]) {
    const ANCHOR_BYTES: usize = 8;
    if bytes.is_empty() {
        return;
    }
    if bytes.len() >= ANCHOR_BYTES {
        tail.clear();
        tail.extend_from_slice(&bytes[bytes.len() - ANCHOR_BYTES..]);
    } else {
        tail.extend_from_slice(bytes);
        if tail.len() > ANCHOR_BYTES {
            let excess = tail.len() - ANCHOR_BYTES;
            tail.drain(..excess);
        }
    }
}

/// Decode the complete zstd frames between `start` and `length`.
///
/// The zstd stream API reports a completed frame directly, so no separate
/// frame-boundary scan is needed: input bytes are handed over in large chunks
/// and the decoder runs continuously across all the frames as they were
/// written. The compressed offset and anchor only move when a frame is
/// complete. If the file ends in the middle of a frame, its decoded bytes are
/// discarded and that frame is read again (with its continuation) next time.
fn read_deepseek_frames(
    file: &mut fs::File,
    start: u64,
    length: u64,
    state: &mut DeepSeekLogState,
    bucket: &mut Bucket,
    offsets: &mut Offsets,
) {
    let mut context = zstd_safe::DCtx::create();
    let mut chunk = vec![0u8; zstd_safe::DCtx::in_size()];
    let mut frame_output: Vec<u8> = Vec::new();
    let mut tail = state.anchor.clone();
    let mut position = start;
    let mut remaining = length.saturating_sub(start);

    while remaining > 0 {
        let want = remaining.min(chunk.len() as u64) as usize;
        let count = match file.read(&mut chunk[..want]) {
            Ok(0) | Err(_) => break,
            Ok(count) => count,
        };
        remaining -= count as u64;
        let chunk_start = position;
        position += count as u64;
        let mut input = zstd_safe::InBuffer::around(&chunk[..count]);
        while input.pos() < count {
            let before = input.pos();
            frame_output.reserve(zstd_safe::DCtx::out_size());
            let start_len = frame_output.len();
            let (result, produced) = {
                // Append at the current position instead of decoding into a
                // side buffer and copying it back: the frame's bytes are
                // already in the buffer `feed` will parse.
                let mut out = zstd_safe::OutBuffer::around_pos(&mut frame_output, start_len);
                let result = context.decompress_stream(&mut out, &mut input);
                (result, out.pos() - start_len)
            };
            let step = match result {
                Ok(step) => step,
                Err(_) => {
                    let _ = context.reset(zstd_safe::ResetDirective::SessionOnly);
                    frame_output.clear();
                    return;
                }
            };
            keep_tail(&mut tail, &chunk[before..input.pos()]);
            if step == 0 {
                state.feed(&frame_output, bucket, offsets);
                frame_output.clear();
                state.offset = chunk_start + input.pos() as u64;
                state.anchor.clear();
                state.anchor.extend_from_slice(&tail);
                #[cfg(test)]
                {
                    state.decoded_frames += 1;
                }
            } else if produced == 0 && input.pos() == before {
                let _ = context.reset(zstd_safe::ResetDirective::SessionOnly);
                frame_output.clear();
                return;
            }
        }
    }
}

/// DeepSeek Harness event log: every `assistant/message` carries the provider's
/// usage for that step (`inputTokens` is the uncached prompt, `cacheReadTokens`
/// and `cacheWriteTokens` sit beside it) and the event's own millisecond
/// timestamp, so usage is attributed to the day it actually happened instead of
/// to the conversation's last-active day.
///
/// `compaction/summary` also carries a usage block, but the harness's own
/// projection totals exclude it, so it is excluded here as well.
fn deepseek_event_line(
    line: &[u8],
    seen: &mut HashSet<u64>,
    bucket: &mut Bucket,
    offsets: &mut Offsets,
) {
    // Most lines are chunks and tool traffic; skipping them before the JSON
    // parse keeps a scan to the one event type that carries usage.
    let Ok(line) = std::str::from_utf8(line) else {
        return;
    };
    if !line.contains("\"assistant/message\"") {
        return;
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
        return;
    };
    if value["type"] != "assistant/message" {
        return;
    }
    if let Some(seq) = value["seq"].as_u64() {
        if !seen.insert(seq) {
            return;
        }
    }
    let Some(at) = value["time"].as_i64() else {
        return;
    };
    let usage = &value["data"]["usage"];
    if !usage.is_object() {
        return;
    }
    let cached = u64_of(usage, "cacheReadTokens");
    let cache_write = u64_of(usage, "cacheWriteTokens");
    let input = u64_of(usage, "inputTokens")
        .saturating_add(cache_write)
        .saturating_add(cached);
    let output = u64_of(usage, "outputTokens");
    if input == 0 && output == 0 {
        return;
    }
    let model = value["data"]["message"]["source"]["model"].as_str();
    bucket.push(
        at,
        TokenCounts {
            input,
            input_cached: cached,
            input_cache_write: cache_write,
            output,
            cost: None,
        },
        model,
        offsets,
    );
}

/// DeepSeek Harness fallback: the session projection keeps one cumulative
/// counter per conversation and no per-turn history, so a conversation counts in
/// the window where it was last active. Used only when the original event logs
/// cannot be read.
fn deepseek(root: &Path, start: i64, end: i64) -> Totals {
    let mut totals = Totals::default();
    let Ok(entries) = fs::read_dir(root) else {
        return totals;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        let Some(value) = read_json(&path) else {
            continue;
        };
        let record = &value["record"];
        let totals_row = &record["rows"]["tokenUsage"]["val"]["totals"];
        let Some(active) = record["rows"]["sessionListMetadata"]["val"]["lastPromptAt"]
            .as_i64()
            .or_else(|| record["identity"]["createdAt"].as_i64())
        else {
            continue;
        };
        if active < start || active > end {
            continue;
        }
        let cached = u64_of(totals_row, "cacheReadTokens");
        let cache_write = u64_of(totals_row, "cacheWriteTokens");
        let counts = TokenCounts {
            input: u64_of(totals_row, "uncachedInputTokens")
                .saturating_add(cache_write)
                .saturating_add(cached),
            input_cached: cached,
            input_cache_write: cache_write,
            output: u64_of(totals_row, "outputTokens"),
            cost: None,
        };
        totals.records += 1;
        totals.counts.add(&counts);
        if counts.input > 0 || counts.output > 0 {
            let model = record["rows"]["modelSelection"]["val"]["lastUsed"]["model"]
                .as_str()
                .or_else(|| record["rows"]["compactionAnsweredRoute"]["val"]["model"].as_str())
                .unwrap_or_default()
                .to_owned();
            totals.unpriced.entry(model).or_default().add(&counts);
        }
    }
    totals
}

enum UsageRequest {
    Refresh,
    Period(Period),
}

/// A background thread that owns one snapshot per period for the menu.
///
/// It is demand-driven: nothing is scanned or priced at startup. Opening the
/// menu (or hovering the tray icon), switching the period, turning the token
/// table on, or choosing Refresh sends a request. Without one the thread is
/// blocked on its channel, so a closed menu costs no usage scan, no price-cache
/// load and no network refresh.
#[derive(Clone)]
pub struct Worker {
    requests: mpsc::Sender<UsageRequest>,
    snapshot: Arc<Mutex<UsageSnapshot>>,
    /// True while a demand-triggered scan runs, so the menu can show its quiet
    /// loading footer and mark the previous token rows stale.
    loading: Arc<AtomicBool>,
    /// The menu's token rows are the only reader. A request while they are
    /// hidden must not load a table nobody can see.
    enabled: Arc<AtomicBool>,
}

impl Worker {
    pub fn spawn(period: Period, enabled: bool, wake: impl Fn() + Send + 'static) -> Self {
        Self::spawn_inner(period, enabled, wake, Roots::system)
    }

    fn spawn_inner(
        period: Period,
        enabled: bool,
        wake: impl Fn() + Send + 'static,
        roots: impl Fn() -> Option<Roots> + Send + 'static,
    ) -> Self {
        let (sender, receiver) = mpsc::channel();
        let snapshot = Arc::new(Mutex::new(UsageSnapshot::empty(period)));
        let shared = Arc::clone(&snapshot);
        let loading = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&loading);
        let enabled = Arc::new(AtomicBool::new(enabled));
        let thread_enabled = Arc::clone(&enabled);
        thread::spawn(move || {
            let mut scanner = Scanner::new();
            // Neither the price catalog nor its refresh is touched until a
            // request actually asks for a table.
            let mut prices: Option<Arc<crate::pricing::PriceStore>> = None;
            let mut period = period;
            let mut last_scan: Option<Instant> = None;

            loop {
                let Ok(first) = receiver.recv() else {
                    break;
                };
                // A click can be a hover, down and up in quick succession;
                // coalesce the whole burst into one scan before starting.
                let mut queued = vec![first];
                while let Ok(request) = receiver.try_recv() {
                    queued.push(request);
                }
                let mut period_changed = false;
                for request in queued {
                    match request {
                        UsageRequest::Refresh => {}
                        UsageRequest::Period(next) => {
                            if next != period {
                                period = next;
                                period_changed = true;
                            }
                        }
                    }
                }
                if !thread_enabled.load(Ordering::Relaxed) {
                    flag.store(false, Ordering::Relaxed);
                    continue;
                }
                // The next click/hover after a scan is a genuine demand; the
                // companion event from the same gesture is not.
                if !period_changed && last_scan.is_some_and(|at| at.elapsed() < REQUEST_COOLDOWN) {
                    continue;
                }
                // Every real scan is visible as loading: the UI keeps the
                // previous figures but marks them stale until this scan lands.
                flag.store(true, Ordering::Relaxed);
                wake();

                let price_store =
                    prices.get_or_insert_with(|| Arc::new(crate::pricing::PriceStore::load()));
                let mut next = match roots() {
                    Some(roots) => scanner.scan(&roots, period, SystemTime::now()),
                    None => UsageSnapshot::empty(period),
                };
                crate::pricing::apply_pricing(&mut next, &price_store.book());
                if let Ok(mut slot) = shared.lock() {
                    *slot = next;
                }
                last_scan = Some(Instant::now());
                flag.store(false, Ordering::Relaxed);
                wake();
                price_store.refresh_if_due();
                // The cost row is converted into the menu language's currency,
                // so the rate table rides along with the price refresh.
                crate::currency::refresh_if_due();
            }
        });
        Self {
            requests: sender,
            snapshot,
            loading,
            enabled,
        }
    }

    pub fn snapshot(&self) -> UsageSnapshot {
        self.snapshot
            .lock()
            .map(|snapshot| snapshot.clone())
            .unwrap_or_else(|error| error.into_inner().clone())
    }

    /// Whether a visible token table currently wants the worker. Turning it off
    /// clears any loading state that a previous request left behind.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
        if !enabled {
            self.loading.store(false, Ordering::Relaxed);
        }
    }

    /// Ask for a scan because the menu is about to be seen. Repeated events from
    /// the same click/hover are coalesced by the thread.
    pub fn request_refresh(&self) {
        if self.enabled.load(Ordering::Relaxed) {
            let _ = self.requests.send(UsageRequest::Refresh);
        }
    }

    pub fn set_period(&self, period: Period) {
        self.loading.store(true, Ordering::Relaxed);
        let _ = self.requests.send(UsageRequest::Period(period));
    }

    /// Whether an on-demand scan is still running. Each such scan sets this
    /// true before starting, so a menu opened mid-refresh can show its previous
    /// figures as stale instead of presenting them as current.
    pub fn is_loading(&self) -> bool {
        self.loading.load(Ordering::Relaxed)
    }
}

fn u64_of(value: &serde_json::Value, key: &str) -> u64 {
    value[key].as_u64().unwrap_or(0)
}

fn read_json(path: &Path) -> Option<serde_json::Value> {
    let file = fs::File::open(path).ok()?;
    serde_json::from_reader(BufReader::new(file)).ok()
}

fn jsonl(path: &Path) -> Vec<serde_json::Value> {
    let Ok(file) = fs::File::open(path) else {
        return Vec::new();
    };
    BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect()
}

/// Whether the file was written at or after `start`. A JSONL log is append-only,
/// so a file whose last write precedes the window cannot contain a record inside
/// it; skipping it is what keeps the day view free of a full history scan.
fn touched_since(path: &Path, start: i64) -> bool {
    path.metadata()
        .and_then(|metadata| metadata.modified())
        .ok()
        .map(|modified| epoch_millis(modified) >= start)
        .unwrap_or(false)
}

fn jsonl_files(root: &Path, depth: usize) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_jsonl(root, depth, &mut files);
    files
}

fn collect_jsonl(directory: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_jsonl(&path, depth - 1, files);
        } else if path.extension().and_then(|value| value.to_str()) == Some("jsonl") {
            files.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("asi-usage-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn write(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("parent");
        }
        let mut file = fs::File::create(path).expect("create");
        file.write_all(text.as_bytes()).expect("write");
    }

    fn utc(text: &str) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(parse_rfc3339_millis(text).unwrap() / 1_000).unwrap()
    }

    fn roots(dir: &Path) -> Roots {
        Roots {
            claude: dir.join("claude"),
            codex: dir.join("codex"),
            opencode: dir.join("opencode.db"),
            pi: dir.join("pi"),
            deepseek: dir.join("deepseek"),
            deepseek_sessions: dir.join("deepseek-sessions"),
            gemini: dir.join("gemini"),
            grok: dir.join("grok"),
            cursor_desktop: dir.join("cursor-desktop.vscdb"),
        }
    }

    /// Every JSONL test scans one window that starts at the epoch, so the local
    /// day buckets are compared without depending on the machine's timezone.
    fn totals(kind: Kind, root: &Path, end: i64) -> Totals {
        let mut scanner = Scanner::new();
        let mut offsets = Offsets::fixed(0);
        let last_day = offsets.day(end);
        scanner.jsonl_totals(kind, root, 0, 0, last_day, &mut offsets)
    }

    #[test]
    fn day_window_starts_at_local_midnight() {
        let now = utc("2026-10-17T05:30:00Z");
        let offset = UtcOffset::from_hms(8, 0, 0).unwrap();
        let start = boundary_at(Period::Day, now, offset);
        assert_eq!(start, 1_792_166_400_000, "2026-10-17T00:00+08:00");
    }

    #[test]
    fn week_window_starts_on_monday() {
        // 2026-10-17 is a Saturday, so the week starts on Monday the 12th.
        let now = utc("2026-10-17T05:30:00Z");
        let offset = UtcOffset::from_hms(8, 0, 0).unwrap();
        let start = boundary_at(Period::Week, now, offset);
        assert_eq!(start, 1_791_734_400_000, "2026-10-12T00:00+08:00");
    }

    #[test]
    fn month_window_starts_on_the_first() {
        let now = utc("2026-10-17T05:30:00Z");
        let offset = UtcOffset::from_hms(8, 0, 0).unwrap();
        let start = boundary_at(Period::Month, now, offset);
        assert_eq!(start, 1_790_784_000_000, "2026-10-01T00:00+08:00");
    }

    #[test]
    fn yesterday_and_last_seven_days_start_at_local_midnight() {
        let now = utc("2026-10-17T05:30:00Z");
        let offset = UtcOffset::from_hms(8, 0, 0).unwrap();
        let today = boundary_at(Period::Day, now, offset);
        assert_eq!(
            boundary_at(Period::Yesterday, now, offset),
            today - 86_400_000
        );
        assert_eq!(
            boundary_at(Period::LastSevenDays, now, offset),
            today - 6 * 86_400_000
        );
    }

    #[test]
    fn yesterday_ends_just_before_today_midnight() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_millis(1_792_150_800_000);
        let (start, end) = window_bounds(Period::Yesterday, now);
        assert_eq!(end, window_start(Period::Day, now) - 1);
        assert!(start < end);
        assert_eq!(
            window_bounds(Period::LastSevenDays, now).1,
            epoch_millis(now)
        );
    }

    #[test]
    fn a_local_evening_still_belongs_to_the_same_day() {
        // 23:30 local (+08:00) is 15:30 UTC, and its window began at local
        // midnight — the boundary must not be derived from the UTC date.
        let offset = UtcOffset::from_hms(8, 0, 0).unwrap();
        assert_eq!(
            boundary_at(Period::Day, utc("2026-10-17T15:30:00Z"), offset),
            boundary_at(Period::Day, utc("2026-10-17T00:00:01Z"), offset)
        );
    }

    #[test]
    fn periods_round_trip_through_the_config() {
        for period in Period::ALL {
            assert_eq!(Period::from_key(period.key()), period);
            assert!(!period.label().is_empty());
        }
        assert_eq!(Period::from_key("nonsense"), Period::Day);
    }

    #[test]
    fn parses_the_timestamps_the_logs_write() {
        assert_eq!(parse_rfc3339_millis("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(
            parse_rfc3339_millis("2026-08-17T14:20:51.810Z"),
            Some(1_786_976_451_810)
        );
        // A fraction shorter than three digits is a decimal fraction, not
        // milliseconds: `.8` is 800 ms, not 8 ms.
        assert_eq!(
            parse_rfc3339_millis("2026-08-17T14:20:51.8Z"),
            Some(1_786_976_451_800)
        );
        // An explicit offset is honoured.
        assert_eq!(
            parse_rfc3339_millis("2026-08-17T22:20:51.810+08:00"),
            Some(1_786_976_451_810)
        );
        assert_eq!(parse_rfc3339_millis("not a timestamp"), None);
    }

    #[test]
    fn claude_counts_each_message_once() {
        let dir = temp_dir("claude");
        let message = |id: &str, input: u64, cached: u64, output: u64| {
            json!({
                "type": "assistant",
                "timestamp": "2026-10-17T09:00:00.000Z",
                "message": {
                    "id": id,
                    "model": "claude-sonnet-4-5",
                    "usage": {
                        "input_tokens": input,
                        "cache_creation_input_tokens": 7,
                        "cache_read_input_tokens": cached,
                        "output_tokens": output
                    }
                }
            })
            .to_string()
        };
        write(
            &dir.join("claude/-Users-me-proj/session.jsonl"),
            &format!(
                "{}\n{}\n{}\n",
                message("m1", 100, 900, 10),
                message("m1", 100, 900, 10),
                message("m2", 5, 0, 3)
            ),
        );
        let totals = totals(
            Kind::Claude,
            &dir.join("claude"),
            parse_rfc3339_millis("2027-01-01T00:00:00Z").unwrap(),
        );
        assert_eq!(totals.records, 2, "the duplicated record is counted once");
        assert_eq!(totals.counts.input, 100 + 7 + 900 + 5 + 7);
        assert_eq!(totals.counts.input_cached, 900);
        assert_eq!(totals.counts.input_cache_write, 14);
        assert_eq!(totals.counts.output, 13);
        assert_eq!(totals.counts.cost, None);
        let unpriced = totals
            .unpriced
            .get("claude-sonnet-4-5")
            .expect("the model is kept for pricing");
        assert_eq!(unpriced.input, 100 + 7 + 900 + 5 + 7);
    }

    #[test]
    fn codex_differences_the_cumulative_counter() {
        let dir = temp_dir("codex");
        let event = |stamp: &str, input: u64, cached: u64, output: u64| {
            json!({
                "type": "event_msg",
                "timestamp": stamp,
                "payload": {
                    "type": "token_count",
                    "info": { "total_token_usage": {
                        "input_tokens": input,
                        "cached_input_tokens": cached,
                        "output_tokens": output,
                        "total_tokens": input + output
                    }}
                }
            })
            .to_string()
        };
        let context = json!({
            "type": "turn_context",
            "payload": { "model": "gpt-5.4" }
        })
        .to_string();
        write(
            &dir.join("codex/2026/10/17/rollout-a.jsonl"),
            &format!(
                "{}\n{}\n{}\n{}\n{}\n",
                context,
                event("2026-10-16T10:00:00.000Z", 100, 50, 10),
                event("2026-10-16T11:00:00.000Z", 200, 100, 20),
                event("2026-10-17T10:00:00.000Z", 700, 400, 80),
                event("2026-10-17T11:00:00.000Z", 1000, 600, 120),
            ),
        );
        let root = dir.join("codex");
        let end = parse_rfc3339_millis("2027-01-01T00:00:00Z").unwrap();
        let all = totals(Kind::Codex, &root, end);
        assert_eq!(all.records, 4);
        assert_eq!(
            all.counts.input, 1000,
            "cumulative deltas add up to the last"
        );
        assert_eq!(all.counts.output, 120);
        assert_eq!(
            all.unpriced.get("gpt-5.4").map(|tokens| tokens.input),
            Some(1000)
        );

        // From the 17th on, only the last two turns count: the earlier deltas
        // stay in their own day bucket instead of inflating today.
        let mut scanner = Scanner::new();
        let mut offsets = Offsets::fixed(0);
        let start = parse_rfc3339_millis("2026-10-17T00:00:00Z").unwrap();
        let start_day = offsets.day(start);
        let last_day = offsets.day(end);
        let window =
            scanner.jsonl_totals(Kind::Codex, &root, start, start_day, last_day, &mut offsets);
        assert_eq!(window.records, 2);
        assert_eq!(window.counts.input, 800, "700 + 300 in-window input tokens");
        assert_eq!(window.counts.input_cached, 500);
        assert_eq!(window.counts.output, 100);
    }

    #[test]
    fn a_rollout_that_opens_with_a_thread_total_only_counts_its_own_turn() {
        // The shape a resumed thread can write: the first event already carries
        // the history, while `last_token_usage` describes the turn itself.
        let dir = temp_dir("codex-resume");
        let event = |input: u64, last_input: u64, output: u64, last_output: u64| {
            json!({
                "type": "event_msg",
                "timestamp": "2026-10-17T10:00:00.000Z",
                "payload": {
                    "type": "token_count",
                    "info": {
                        "total_token_usage": { "input_tokens": input, "output_tokens": output },
                        "last_token_usage": { "input_tokens": last_input, "output_tokens": last_output }
                    }
                }
            })
            .to_string()
        };
        write(
            &dir.join("codex/rollout-b.jsonl"),
            &format!(
                "{}\n{}\n",
                event(5_000_000, 1_200, 40_000, 30),
                event(5_003_000, 3_000, 40_100, 100),
            ),
        );
        let totals = totals(
            Kind::Codex,
            &dir.join("codex"),
            parse_rfc3339_millis("2027-01-01T00:00:00Z").unwrap(),
        );
        assert_eq!(totals.records, 2);
        assert_eq!(
            totals.counts.input, 4_200,
            "1_200 for the first turn + the 3_000 its successor added"
        );
        assert_eq!(totals.counts.output, 130);
    }

    #[test]
    fn pi_sums_messages_and_reads_the_cost() {
        let dir = temp_dir("pi");
        let at = 1_791_000_000_000i64;
        let message = |id: &str, input: u64, cached: u64, output: u64, cost: f64| {
            json!({
                "type": "message",
                "message": {
                    "role": "assistant",
                    "responseId": id,
                    "timestamp": at,
                    "usage": {
                        "input": input,
                        "cacheRead": cached,
                        "cacheWrite": 1,
                        "output": output,
                        "cost": { "total": cost }
                    }
                }
            })
            .to_string()
        };
        write(
            &dir.join("pi/-Users-me-proj/session.jsonl"),
            &format!(
                "{}\n{}\n",
                message("r1", 10, 90, 5, 0.25),
                message("r1", 10, 90, 5, 0.25),
            ),
        );
        let totals = totals(Kind::Pi, &dir.join("pi"), at + 1_000);
        assert_eq!(totals.records, 1, "one response, reported once");
        assert_eq!(totals.counts.input, 10 + 90 + 1);
        assert_eq!(totals.counts.input_cached, 90);
        assert_eq!(totals.counts.output, 5);
        assert_eq!(totals.counts.cost, Some(Cost::recorded(0.25)));
    }

    #[test]
    fn pi_zero_cost_is_priced_from_the_catalog_instead() {
        let dir = temp_dir("pi-zero");
        let at = 1_791_000_000_000i64;
        let message = |id: &str, cost: f64, from_provider: bool| {
            json!({
                "type": "message",
                "message": {
                    "role": "assistant",
                    "responseId": id,
                    "timestamp": at,
                    "model": "deepseek/deepseek-flash",
                    "usage": {
                        "input": 10,
                        "cacheRead": 90,
                        "cacheWrite": 0,
                        "output": 5,
                        "cost": {
                            "total": cost,
                            "totalFromProvider": from_provider
                        }
                    }
                }
            })
            .to_string()
        };
        write(
            &dir.join("pi/-Users-me-proj/session.jsonl"),
            &format!(
                "{}\n{}\n",
                // Pi's own table did not know the model: the zero is not a price.
                message("r1", 0.0, false),
                // The provider reported a genuinely free call: keep the zero.
                message("r2", 0.0, true),
            ),
        );
        let totals = totals(Kind::Pi, &dir.join("pi"), at + 1_000);
        assert_eq!(totals.records, 2);
        assert_eq!(
            totals.counts.cost,
            Some(Cost::recorded(0.0)),
            "only the provider-reported zero is a recorded amount"
        );
        let unpriced = totals
            .unpriced
            .get("deepseek/deepseek-flash")
            .expect("the zero-cost response stays available for estimation");
        assert_eq!(unpriced.input, 100);
        assert_eq!(unpriced.output, 5);
    }

    #[test]
    fn gemini_counts_each_response_and_reads_the_cached_share() {
        let dir = temp_dir("gemini");
        let at = 1_779_542_660_988i64;
        let now = SystemTime::UNIX_EPOCH + Duration::from_millis(at as u64);
        let message = |id: &str, input: u64, cached: u64, output: u64, thoughts: u64| {
            json!({
                "id": id,
                "timestamp": "2026-05-23T13:24:20.988Z",
                "type": "gemini",
                "model": "gemini-2.5-flash",
                "content": "ok",
                "tokens": {
                    "input": input,
                    "cached": cached,
                    "output": output,
                    "thoughts": thoughts,
                    "tool": 3,
                    "total": input + output + thoughts + 3
                }
            })
            .to_string()
        };
        // A legacy whole-object session.
        write(
            &dir.join("gemini/project/chats/session-2026-05-23T13-23-10f5b247.json"),
            &json!({
                "sessionId": "s1",
                "messages": [
                    { "id": "u1", "type": "user", "timestamp": "2026-05-23T13:23:51.979Z", "content": "hi" },
                    serde_json::from_str::<serde_json::Value>(&message("g1", 100, 80, 10, 2)).unwrap()
                ]
            })
            .to_string(),
        );
        let totals = Scanner::new().scan(&roots(&dir), Period::Day, now);
        let gemini = totals
            .agents
            .iter()
            .find(|agent| agent.kind == "Gemini")
            .expect("gemini column");
        let counts = gemini.counts.expect("usage");
        assert_eq!(counts.input, 103, "the tool-use prompt is input too");
        assert_eq!(counts.input_cached, 80);
        assert_eq!(counts.output, 12, "thinking is output too");
        assert_eq!(
            gemini
                .unpriced
                .get("gemini-2.5-flash")
                .map(|tokens| tokens.input),
            Some(103)
        );

        // The whole-object record must land in the right local day.
        assert!(at >= window_start(Period::Day, now));
    }

    #[test]
    fn grok_reads_completed_turn_usage_once_per_prompt() {
        let dir = temp_dir("grok-usage");
        let line = |prompt: &str, input: u64, output: u64, cached: u64| {
            json!({
                "timestamp": 1_781_868_672,
                "params": {
                    "update": {
                        "sessionUpdate": "turn_completed",
                        "prompt_id": prompt,
                        "usage": {
                            "inputTokens": input,
                            "outputTokens": output,
                            "cachedReadTokens": cached,
                            "cacheCreationTokens": 2,
                            "costUsdTicks": 1_500_000_000
                        }
                    }
                }
            })
            .to_string()
        };
        write(
            &dir.join("grok/%2FUsers%2Fme%2Fproject/%2F019edf9c-0/updates.jsonl"),
            &format!(
                "{}\n{}\n{}\n",
                line("p1", 100, 10, 40),
                line("p1", 120, 12, 50),
                line("p2", 7, 3, 0)
            ),
        );
        let totals = totals(
            Kind::Grok,
            &dir.join("grok"),
            parse_rfc3339_millis("2027-01-01T00:00:00Z").unwrap(),
        );
        assert_eq!(totals.records, 2, "the re-emitted turn is counted once");
        assert_eq!(totals.counts.input, 127);
        assert_eq!(totals.counts.input_cached, 50);
        assert_eq!(totals.counts.input_cache_write, 4);
        assert_eq!(totals.counts.output, 15);
        assert_eq!(totals.counts.cost, Some(Cost::recorded(0.3)));
    }

    #[test]
    fn cursor_desktop_reads_the_bubble_token_counts() {
        let dir = temp_dir("cursor-desktop");
        let path = dir.join("state.vscdb");
        let connection = Connection::open(&path).expect("database");
        connection
            .execute_batch("CREATE TABLE cursorDiskKV (key text PRIMARY KEY, value text NOT NULL);")
            .expect("schema");
        let insert = |id: &str, input: u64, output: u64| {
            let value = json!({
                "bubbleId": id,
                "type": 2,
                "createdAt": "2026-11-22T01:00:01.000Z",
                "tokenCount": { "inputTokens": input, "outputTokens": output }
            })
            .to_string();
            connection
                .execute(
                    "INSERT INTO cursorDiskKV (key, value) VALUES (?1, ?2)",
                    rusqlite::params![format!("bubbleId:c1:{id}"), value],
                )
                .expect("insert");
        };
        insert("a1", 100, 10);
        insert("a2", 50, 5);
        insert("a3", 0, 0);
        connection
            .execute(
                "INSERT INTO cursorDiskKV (key, value) VALUES (?1, ?2)",
                rusqlite::params![
                    "composerData:c1",
                    json!({
                        "composerId": "c1",
                        "modelConfig": { "modelName": "claude-4.5-sonnet-thinking" }
                    })
                    .to_string()
                ],
            )
            .expect("insert composer");
        let mut scanner = Scanner::new();
        let mut offsets = Offsets::fixed(0);
        let totals = scanner.cursor_desktop_totals(&path, 0, 0, i32::MAX, &mut offsets);
        assert_eq!(totals.records, 2, "zero-token bubbles are not records");
        assert_eq!(totals.counts.input, 150);
        assert_eq!(totals.counts.input_cached, 0);
        assert_eq!(totals.counts.output, 15);
        assert_eq!(totals.counts.cost, None);
        assert_eq!(
            totals
                .unpriced
                .get("claude-4.5-sonnet-thinking")
                .map(|tokens| tokens.input),
            Some(150),
            "a `default` bubble takes its composer's model"
        );
    }

    #[test]
    fn a_file_is_reused_until_it_changes() {
        let dir = temp_dir("cache");
        let path = dir.join("cache/-proj/session.jsonl");
        write(
            &path,
            &format!(
                "{}\n",
                json!({
                    "type": "message",
                    "message": {
                        "role": "assistant",
                        "responseId": "r1",
                        "timestamp": 1_791_000_000_000i64,
                        "usage": { "input": 5, "output": 1, "cost": { "total": 0.1 } }
                    }
                })
            ),
        );
        let mut scanner = Scanner::new();
        let mut offsets = Offsets::fixed(0);
        assert_eq!(scanner.files.len(), 0);
        let first = scanner
            .bucket(Kind::Pi, &path, &mut offsets)
            .between(0, i32::MAX)
            .1;
        assert_eq!(scanner.files.len(), 1);
        let second = scanner
            .bucket(Kind::Pi, &path, &mut offsets)
            .between(0, i32::MAX)
            .1;
        assert_eq!(first, second);

        // Appending a record invalidates the cached parse.
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("append");
        writeln!(
            file,
            "{}",
            json!({
                "type": "message",
                "message": {
                    "role": "assistant",
                    "responseId": "r2",
                    "timestamp": 1_791_000_100_000i64,
                    "usage": { "input": 7, "output": 2, "cost": { "total": 0.2 } }
                }
            })
        )
        .expect("write");
        drop(file);
        let third = scanner
            .bucket(Kind::Pi, &path, &mut offsets)
            .between(0, i32::MAX)
            .1;
        assert_eq!(third.input, 12);
        assert_eq!(third.output, 3);
    }

    #[test]
    fn opencode_runs_one_query_over_its_messages() {
        let dir = temp_dir("opencode");
        let database = dir.join("opencode.db");
        let connection = Connection::open(&database).expect("database");
        connection
            .execute_batch(
                "CREATE TABLE message (id text PRIMARY KEY, time_created integer NOT NULL, data text NOT NULL);",
            )
            .expect("schema");
        let insert = |id: &str, at: i64, data: serde_json::Value| {
            connection
                .execute(
                    "INSERT INTO message (id, time_created, data) VALUES (?1, ?2, ?3)",
                    rusqlite::params![id, at, data.to_string()],
                )
                .expect("insert");
        };
        let at = 1_791_000_000_000i64;
        // A message from a release that has no `reasoning` field, and one that
        // reports reasoning beside output: neither may lose its whole output.
        let assistant = |input: u64, read: u64, write: u64, output: u64, cost: f64| {
            json!({
                "role": "assistant",
                "tokens": {
                    "input": input,
                    "output": output,
                    "cache": { "read": read, "write": write }
                },
                "cost": cost
            })
        };
        let reasoning = |input: u64, output: u64, reasoning: u64| {
            json!({
                "role": "assistant",
                "tokens": {
                    "input": input,
                    "output": output,
                    "reasoning": reasoning,
                    "cache": { "read": 0, "write": 0 }
                },
                "cost": 0.0
            })
        };
        insert("a1", at, assistant(10, 100, 1, 5, 0.5));
        insert("a2", at - 86_400_000 * 2, assistant(1_000, 0, 0, 50, 9.0));
        insert("a3", at, reasoning(20, 7, 3));
        insert("u1", at, json!({ "role": "user" }));
        let totals = opencode(&database, at - 1_000, at + 1_000);
        assert_eq!(totals.records, 2);
        assert_eq!(totals.counts.input, 131);
        assert_eq!(totals.counts.input_cached, 100);
        assert_eq!(totals.counts.output, 15, "reasoning is output too");
        assert_eq!(totals.counts.cost, Some(Cost::recorded(0.5)));
    }

    #[test]
    fn deepseek_reads_the_projection_totals_of_active_sessions() {
        let dir = temp_dir("deepseek");
        let at = 1_791_000_000_000i64;
        let session = |last_prompt: Option<i64>, input: u64, read: u64, output: u64| {
            json!({
                "version": 7,
                "record": {
                    "identity": { "createdAt": at - 5_000 },
                    "rows": {
                        "tokenUsage": { "val": { "totals": {
                            "uncachedInputTokens": input,
                            "cacheReadTokens": read,
                            "cacheWriteTokens": 2,
                            "outputTokens": output
                        }}},
                        "modelSelection": { "val": { "lastUsed": {
                            "provider": "deepseek-account",
                            "model": "deepseek-flash"
                        }}},
                        "sessionListMetadata": { "val": { "lastPromptAt": last_prompt } }
                    }
                }
            })
            .to_string()
        };
        write(
            &dir.join("deepseek/session-a.json"),
            &session(Some(at), 500, 1_000, 60),
        );
        write(
            &dir.join("deepseek/session-b.json"),
            &session(Some(at - 86_400_000), 7, 7, 7),
        );
        write(
            &dir.join("deepseek/session-c.json"),
            &json!({ "version": 99, "record": {} }).to_string(),
        );
        let totals = deepseek(&dir.join("deepseek"), at - 1_000, at + 1_000);
        assert_eq!(totals.records, 1, "only the session active in the window");
        assert_eq!(totals.counts.input, 500 + 1_000 + 2);
        assert_eq!(totals.counts.input_cached, 1_000);
        assert_eq!(totals.counts.input_cache_write, 2);
        assert_eq!(totals.counts.output, 60);
        assert_eq!(
            totals
                .unpriced
                .get("deepseek-flash")
                .map(|tokens| tokens.input),
            Some(1_502)
        );
    }

    fn zstd_frame(text: &str) -> Vec<u8> {
        use std::io::Write;
        // A streaming encoder writes a frame with no known content size, the
        // same shape the harness appends. Tests that need a split line or a
        // partial frame can use the bytes directly.
        let mut encoder = zstd::stream::write::Encoder::new(Vec::new(), 0).expect("zstd encoder");
        encoder.write_all(text.as_bytes()).expect("zstd input");
        encoder.finish().expect("zstd output")
    }

    fn append(path: &Path, bytes: &[u8]) {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(path)
            .expect("open for append");
        file.write_all(bytes).expect("append");
    }

    fn write_zstd(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("directories");
        }
        fs::write(path, zstd_frame(text)).expect("write zstd file");
    }

    fn deepseek_event(at: i64, seq: u64, input: u64, read: u64, write: u64, output: u64) -> String {
        json!({
            "type": "assistant/message",
            "seq": seq,
            "time": at,
            "data": {
                "message": {
                    "role": "assistant",
                    "source": { "kind": "model", "model": "deepseek/deepseek-flash" }
                },
                "usage": {
                    "inputTokens": input,
                    "outputTokens": output,
                    "cacheReadTokens": read,
                    "cacheWriteTokens": write
                }
            }
        })
        .to_string()
    }

    #[test]
    fn deepseek_event_logs_attribute_usage_by_event_timestamp() {
        let dir = temp_dir("deepseek-events");
        let at = 1_791_000_000_000i64;
        let next_day = at + 86_400_000;
        let compaction = json!({
            "type": "compaction/summary",
            "seq": 2,
            "time": at + 10,
            "data": {
                "model": "deepseek-v4.1-flash",
                "usage": { "inputTokens": 999, "outputTokens": 99 }
            }
        })
        .to_string();
        write_zstd(
            &dir.join("deepseek-sessions/proj/session-x/session.v4.jsonl.zstd"),
            &format!(
                "{}\n{}\n{}\n{}\n",
                deepseek_event(at, 1, 10, 90, 1, 5),
                // A replayed seq is the same step, not a second charge.
                deepseek_event(at, 1, 10, 90, 1, 5),
                compaction,
                deepseek_event(next_day, 3, 7, 0, 0, 3),
            ),
        );
        let mut scanner = Scanner::new();
        let mut offsets = Offsets::fixed(0);
        let day_one = offsets.day(at);
        let totals = scanner
            .deepseek_event_totals(&dir.join("deepseek-sessions"), 0, 0, day_one, &mut offsets)
            .expect("event logs are readable");
        assert_eq!(totals.records, 1, "one step in the window, once");
        assert_eq!(totals.counts.input, 10 + 90 + 1);
        assert_eq!(totals.counts.input_cached, 90);
        assert_eq!(totals.counts.input_cache_write, 1);
        assert_eq!(totals.counts.output, 5);
        assert!(totals.counts.cost.is_none(), "usage is priced later");
        assert_eq!(
            totals
                .unpriced
                .get("deepseek/deepseek-flash")
                .map(|tokens| tokens.input),
            Some(101)
        );

        // The next day's event lands in its own bucket, not in day one.
        let totals = scanner
            .deepseek_event_totals(
                &dir.join("deepseek-sessions"),
                0,
                day_one + 1,
                day_one + 1,
                &mut offsets,
            )
            .expect("event logs are readable");
        assert_eq!(totals.records, 1);
        assert_eq!(totals.counts.input, 7);
        assert_eq!(totals.counts.output, 3);
    }

    #[test]
    fn deepseek_reads_only_frames_appended_since_the_last_scan() {
        let dir = temp_dir("deepseek-incremental");
        let root = dir.join("deepseek-sessions");
        let path = root.join("proj/session-x/session.v4.jsonl.zstd");
        let at = 1_791_000_000_000i64;
        let mut offsets = Offsets::fixed(0);
        let day = offsets.day(at);
        write_zstd(&path, &format!("{}\n", deepseek_event(at, 1, 10, 0, 0, 5)));
        let mut scanner = Scanner::new();
        let totals = scanner
            .deepseek_event_totals(&root, 0, 0, day, &mut offsets)
            .expect("event logs");
        assert_eq!(totals.records, 1);
        assert_eq!(
            scanner.files[&path]
                .deepseek
                .as_ref()
                .expect("state")
                .offset,
            fs::metadata(&path).expect("metadata").len()
        );
        assert_eq!(
            scanner.files[&path]
                .deepseek
                .as_ref()
                .expect("state")
                .decoded_frames,
            1
        );

        append(
            &path,
            &zstd_frame(&format!("{}\n", deepseek_event(at + 1, 2, 20, 0, 0, 7))),
        );
        let totals = scanner
            .deepseek_event_totals(&root, 0, 0, day, &mut offsets)
            .expect("event logs");
        assert_eq!(totals.records, 2);
        assert_eq!(totals.counts.input, 30);
        assert_eq!(totals.counts.output, 12);
        let state = scanner.files[&path].deepseek.as_ref().expect("state");
        assert_eq!(state.offset, fs::metadata(&path).expect("metadata").len());
        assert_eq!(
            state.decoded_frames, 2,
            "the first frame was not decoded again"
        );
        assert!(state.pending.is_empty());

        // A later frame can replay an earlier seq: the dedupe set has to live
        // across incremental reads. A fresh seq in the next frame still counts.
        let mut two_frames =
            zstd_frame(&format!("{}\n", deepseek_event(at + 2, 2, 999, 0, 0, 999)));
        two_frames.extend_from_slice(&zstd_frame(&format!(
            "{}\n",
            deepseek_event(at + 2, 3, 3, 0, 0, 1)
        )));
        append(&path, &two_frames);
        let totals = scanner
            .deepseek_event_totals(&root, 0, 0, day, &mut offsets)
            .expect("event logs");
        assert_eq!(totals.records, 3);
        assert_eq!(totals.counts.input, 33);
        assert_eq!(totals.counts.output, 13);
        assert_eq!(
            scanner.files[&path]
                .deepseek
                .as_ref()
                .expect("state")
                .decoded_frames,
            4
        );

        let totals = scanner
            .deepseek_event_totals(&root, 0, 0, day, &mut offsets)
            .expect("event logs");
        assert_eq!(totals.records, 3, "an unchanged file reuses the bucket");
        assert_eq!(
            scanner.files[&path]
                .deepseek
                .as_ref()
                .expect("state")
                .decoded_frames,
            4
        );
    }

    #[test]
    fn deepseek_waits_for_a_complete_frame_and_joins_lines_split_across_frames() {
        let dir = temp_dir("deepseek-partial-frame");
        let root = dir.join("deepseek-sessions");
        let path = root.join("proj/session-x/session.v4.jsonl.zstd");
        let at = 1_791_000_000_000i64;
        let mut offsets = Offsets::fixed(0);
        let day = offsets.day(at);
        let line = format!("{}\n", deepseek_event(at, 1, 10, 0, 0, 5));
        let split = line.len() / 2;
        let first = zstd_frame(&line[..split]);
        let second = zstd_frame(&line[split..]);
        let third = zstd_frame(&format!("{}\n", deepseek_event(at + 1, 2, 20, 0, 0, 7)));
        fs::create_dir_all(path.parent().expect("parent")).expect("directories");

        // Half a compressed frame is not a frame: nothing is consumed or
        // counted until the rest is written.
        let cut = first.len() / 2;
        fs::write(&path, &first[..cut]).expect("partial frame");
        let mut scanner = Scanner::new();
        let totals = scanner
            .deepseek_event_totals(&root, 0, 0, day, &mut offsets)
            .expect("event logs");
        assert_eq!(totals.records, 0);
        let state = scanner.files[&path].deepseek.as_ref().expect("state");
        assert_eq!(state.offset, 0);
        assert_eq!(state.decoded_frames, 0);
        assert!(state.pending.is_empty());

        append(&path, &first[cut..]);
        let totals = scanner
            .deepseek_event_totals(&root, 0, 0, day, &mut offsets)
            .expect("event logs");
        assert_eq!(totals.records, 0, "the first frame ends mid-line");
        let state = scanner.files[&path].deepseek.as_ref().expect("state");
        assert_eq!(state.offset, first.len() as u64);
        assert_eq!(state.decoded_frames, 1);
        assert!(!state.pending.is_empty());

        append(&path, &second);
        let totals = scanner
            .deepseek_event_totals(&root, 0, 0, day, &mut offsets)
            .expect("event logs");
        assert_eq!(totals.records, 1);
        assert_eq!(totals.counts.input, 10);
        let state = scanner.files[&path].deepseek.as_ref().expect("state");
        assert_eq!(state.offset, (first.len() + second.len()) as u64);
        assert_eq!(state.decoded_frames, 2);
        assert!(state.pending.is_empty());

        append(&path, &third);
        let totals = scanner
            .deepseek_event_totals(&root, 0, 0, day, &mut offsets)
            .expect("event logs");
        assert_eq!(totals.records, 2);
        assert_eq!(totals.counts.input, 30);
    }

    #[test]
    fn deepseek_restarts_when_the_log_is_rewritten_or_truncated() {
        let dir = temp_dir("deepseek-rewrite");
        let root = dir.join("deepseek-sessions");
        let path = root.join("proj/session-x/session.v4.jsonl.zstd");
        let at = 1_791_000_000_000i64;
        let mut offsets = Offsets::fixed(0);
        let day = offsets.day(at);
        write_zstd(&path, &format!("{}\n", deepseek_event(at, 1, 10, 0, 0, 5)));
        let old_length = fs::metadata(&path).expect("metadata").len() as usize;
        let mut scanner = Scanner::new();
        let totals = scanner
            .deepseek_event_totals(&root, 0, 0, day, &mut offsets)
            .expect("event logs");
        assert_eq!(totals.records, 1);

        // Rewrite the same inode in place, long enough that the old offset
        // still looks valid. Only remembering the consumed prefix can tell
        // this apart from an append. Reusing seq 1 checks that dedupe starts
        // over with the new file content.
        let replacement_frame =
            zstd_frame(&format!("{}\n", deepseek_event(at + 2, 1, 77, 0, 0, 9)));
        let mut replacement = Vec::new();
        while replacement.len() < old_length {
            replacement.extend_from_slice(&replacement_frame);
        }
        assert!(replacement.len() >= old_length);
        fs::write(&path, &replacement).expect("rewrite");
        let totals = scanner
            .deepseek_event_totals(&root, 0, 0, day, &mut offsets)
            .expect("event logs");
        assert_eq!(totals.records, 1, "the rewritten file starts over");
        assert_eq!(totals.counts.input, 77);
        assert_eq!(totals.counts.output, 9);

        fs::write(&path, b"").expect("truncate");
        let totals = scanner
            .deepseek_event_totals(&root, 0, 0, day, &mut offsets)
            .expect("event logs");
        assert_eq!(totals.records, 0);
        assert_eq!(totals.counts.input, 0);
        let state = scanner.files[&path].deepseek.as_ref().expect("state");
        assert_eq!(state.offset, 0);
    }

    #[test]
    fn deepseek_falls_back_to_the_projection_without_readable_logs() {
        let dir = temp_dir("deepseek-fallback");
        let at = 1_791_000_000_000i64;
        write(
            &dir.join("deepseek/session-a.json"),
            &json!({
                "version": 7,
                "record": {
                    "identity": { "createdAt": at - 5_000 },
                    "rows": {
                        "tokenUsage": { "val": { "totals": {
                            "uncachedInputTokens": 500,
                            "cacheReadTokens": 1_000,
                            "cacheWriteTokens": 0,
                            "outputTokens": 60
                        }}},
                        "modelSelection": { "val": { "lastUsed": { "model": "deepseek-flash" } } },
                        "sessionListMetadata": { "val": { "lastPromptAt": at } }
                    }
                }
            })
            .to_string(),
        );
        let mut scanner = Scanner::new();
        let mut offsets = Offsets::fixed(0);
        let day = offsets.day(at);
        // No sessions directory at all: the projection carries the answer.
        let totals = scanner.deepseek_totals(
            &dir.join("deepseek-sessions"),
            &dir.join("deepseek"),
            at - 1_000,
            at + 1_000,
            0,
            day,
            &mut offsets,
        );
        assert_eq!(totals.records, 1);
        assert_eq!(totals.counts.input, 1_500);
        assert_eq!(totals.counts.input_cached, 1_000);
        assert_eq!(totals.counts.output, 60);
    }

    #[test]
    fn a_snapshot_sums_only_the_agents_that_reported() {
        let dir = temp_dir("snapshot");
        let roots = roots(&dir);
        let snapshot = Scanner::new().scan(&roots, Period::Day, SystemTime::now());
        assert!(!snapshot.has_data, "an empty tree reports no data");
        assert!(snapshot.total.cost.is_none());
        assert_eq!(snapshot.agents.len(), RESOURCE_AGENTS.len());
        assert!(snapshot.agents.iter().all(|agent| agent.counts.is_none()));
        for (agent, expected) in snapshot.agents.iter().zip(RESOURCE_AGENTS) {
            assert_eq!(agent.kind, expected);
        }
    }

    #[test]
    fn files_older_than_the_window_are_skipped() {
        let dir = temp_dir("stale");
        let path = dir.join("codex/2026/10/17/rollout-old.jsonl");
        write(&path, "{\"type\":\"event_msg\"}\n");
        // The window starts in the future: nothing on disk can be inside it.
        assert!(!touched_since(&path, i64::MAX / 2));
        assert!(touched_since(&path, 0));
    }

    fn wait_for_worker(
        worker: &Worker,
        wakes: &std::sync::mpsc::Receiver<()>,
        done: impl Fn(&Worker) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done(worker) {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "worker did not finish the scan");
            wakes.recv_timeout(left).expect("worker wake");
        }
    }

    #[test]
    fn worker_scans_only_on_demand_and_not_at_startup() {
        let dir = temp_dir("worker-demand");
        let roots = roots(&dir);
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .expect("clock")
            .as_millis() as i64;
        write_zstd(
            &roots
                .deepseek_sessions
                .join("proj/session-x/session.v4.jsonl.zstd"),
            &format!("{}\n", deepseek_event(now, 1, 10, 0, 0, 5)),
        );
        let (wake_tx, wake_rx) = std::sync::mpsc::channel();
        let worker = Worker::spawn_inner(
            Period::Day,
            true,
            move || {
                let _ = wake_tx.send(());
            },
            move || Some(roots.clone()),
        );

        // Starting the tray does not load or price a table nobody asked for.
        assert!(!worker.is_loading());
        assert!(!worker.snapshot().has_data);
        assert!(
            wake_rx.recv_timeout(Duration::from_millis(100)).is_err(),
            "startup must not scan"
        );

        worker.request_refresh();
        wait_for_worker(&worker, &wake_rx, |worker| {
            worker.snapshot().has_data && !worker.is_loading()
        });
        assert_eq!(worker.snapshot().period, Period::Day);

        // Switching the period always rescans and changes the table's window.
        worker.set_period(Period::Week);
        wait_for_worker(&worker, &wake_rx, |worker| {
            worker.snapshot().period == Period::Week && !worker.is_loading()
        });

        // With the token rows hidden, tray demand must not load or update.
        worker.set_enabled(false);
        worker.request_refresh();
        assert!(wake_rx.recv_timeout(Duration::from_millis(150)).is_err());
        assert_eq!(worker.snapshot().period, Period::Week);
    }
}
