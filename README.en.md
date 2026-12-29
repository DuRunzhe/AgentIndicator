# AgentStatusIndicator

**English** | [中文](README.md) | [Changelog](CHANGELOG.en.md) | [变更日志](CHANGELOG.md)

A native tray monitor for AI coding agents (macOS first, with Windows / Linux support). It watches Claude Code, Codex CLI, OpenCode, Gemini CLI, Grok CLI, Cursor (the editor and its `cursor-agent` CLI), DeepSeek Harness and Pi: while a process is alive, sessions are grouped by project and summarized in six states — **waiting for confirmation → waiting for reply → working → ready → error / stopped**. Error, failed, aborted and disconnected signals are surfaced; clicking a row jumps to its terminal, browser or desktop session, and native system notifications fire when human attention is needed.

Source and releases: <https://github.com/DuRunzhe/AgentIndicator>

## Screens

### Tray menu

Every row leads with a six-state lamp and takes the lamp's colour; the token table and Settings follow. CPU and memory are off by default and can be enabled under Settings → Display.

![Tray menu, light](docs/images/menu-light.png)

The same menu in dark appearance: only the row text is lifted; icons keep their own colour.

![Tray menu, dark](docs/images/menu-dark.png)

### Menu bar

The menu bar holds one status item: its icon shows the highest state in play and its text counts the sessions in that state — one state at a time.

![The menu bar in each state](docs/images/menubar.png)

> These are not screenshots but renders of the real drawing code; projects, session titles and figures are examples.

## Installation

The current release is **v0.2.52-alpha.1**: macOS arm64 ships a Developer ID signed and notarized `.app`; x86_64 macOS, Windows and Linux (x86_64 / ARM64) binaries and the npm package are produced by the [release workflow](.github/workflows/release.yml).

### curl (macOS / Linux)

```bash
curl -fsSL https://raw.githubusercontent.com/DuRunzhe/AgentIndicator/main/scripts/install.sh | sh
# Pin a version:
curl -fsSL https://raw.githubusercontent.com/DuRunzhe/AgentIndicator/main/scripts/install.sh | VERSION=0.2.52-alpha.1 sh
# Install elsewhere:
curl -fsSL https://raw.githubusercontent.com/DuRunzhe/AgentIndicator/main/scripts/install.sh | PREFIX=/usr/local/bin sh
```

Without `VERSION`, the script resolves the latest release through the GitHub API, the `releases/latest` redirect and the npm registry in turn; pin a version only if all three are unreachable. To update, re-run the install command. On macOS (Apple Silicon) it also downloads the notarized `.app` into `/Applications` (falling back to `~/Applications`), launchable from Launchpad or `open -a AgentStatusIndicator`; the CLI binary goes to `${PREFIX:-$HOME/.local}/bin`. macOS x86_64 gets no notarized `.app` in the release — use npm or Bun if you want the bundle. On Linux the script picks the architecture from `uname -m` and writes `$XDG_DATA_HOME/applications/agent-status-indicator.desktop` (default `~/.local/share`) plus `icons/hicolor/…` icons; the desktop environment needs AppIndicator / StatusNotifier support.

### npm / Bun (cross-platform)

```bash
npm install -g agent-status-indicator       # update: npm update -g agent-status-indicator
bun install -g agent-status-indicator       # update: bun update -g agent-status-indicator
```

The npm package bundles prebuilt binaries for every platform — no Rust or native Node toolchain is needed. macOS (Apple Silicon) includes the notarized `.app`, so Gatekeeper will not block it. Bun reads the npm registry directly; its global directory defaults to `$(bun pm root -g)` and command entry points live in `~/.bun/bin`. After installing, launch the tray with `agent-status-indicator`.

### Homebrew (macOS / Linux)

The tap is the source repository itself, with `Formula/agent-status-indicator.rb` committed alongside the code. Homebrew 7 requires a third-party tap to be trusted once (recorded in `~/.homebrew/trust.json`; undo with `brew untrust DuRunzhe/agentindicator`):

```bash
brew tap DuRunzhe/agentindicator https://github.com/DuRunzhe/AgentIndicator
brew trust DuRunzhe/agentindicator
brew install DuRunzhe/agentindicator/agent-status-indicator
brew update && brew upgrade DuRunzhe/agentindicator/agent-status-indicator
```

The former standalone tap `DuRunzhe/tap` is archived and pinned at its last release. To migrate, run `brew uninstall DuRunzhe/tap/agent-status-indicator`, `brew untap DuRunzhe/tap`, then install as above. macOS and Linux x86_64 / ARM64 are supported; on Linux the formula installs `libayatana-appindicator` (with GTK3), and the official binaries are built on Ubuntu 24.04, requiring glibc 2.39+ (Ubuntu 24.04+, Debian 13+).

Homebrew installs the **CLI binary only** (`$(brew --prefix)/opt/agent-status-indicator/bin/agent-status-indicator`; `$(brew --prefix)/bin/agent-status-indicator` is a symlink) and **no macOS `.app`**. Run `agent-status-indicator`, enable “Start at login” in Settings, or use `brew services start agent-status-indicator`; for a `.app` in Launchpad / Spotlight use npm or Bun and uninstall the Homebrew one. On Linux a brew install writes no desktop entry: run it inside the desktop session or use the in-app “Start at login”; `brew services` is not recommended because a systemd user unit does not inherit the session's display variables.

### Windows

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://raw.githubusercontent.com/DuRunzhe/AgentIndicator/main/scripts/install.ps1 | iex"
winget install --id DuRunzhe.AgentStatusIndicator     # once merged into microsoft/winget-pkgs
winget upgrade --id DuRunzhe.AgentStatusIndicator
```

The PowerShell script places the executable at `%LOCALAPPDATA%\Programs\AgentStatusIndicator\agent-status-indicator.exe`, adds that directory to the user PATH and creates no Start Menu shortcut; re-run the installer to update. “Start at login” is available in Settings. Once merged, winget manages the location and registers the Start Menu entry itself.

### GitHub Releases

Download the platform `tar.gz` / `zip` or npm `tgz` from <https://github.com/DuRunzhe/AgentIndicator/releases>; install scripts verify the `.sha256` beside each asset. The `tar.gz` / `zip` assets contain the CLI binary only; the notarized `.app` ships separately as the darwin-arm64 `*.app.tar.gz` (also inside the npm `tgz`) and the curl command above installs it on Apple Silicon. For a manual unzip you choose the install location and whether to create a Start Menu / desktop entry.

### Add to your applications (optional)

- **macOS (Apple Silicon)**: curl does it automatically. With npm / Bun, copy the bundled notarized `.app`; remove the old copy in `/Applications` before updating:

  ```bash
  cp -R "$(npm root -g)/agent-status-indicator/app/darwin-arm64/AgentStatusIndicator.app" /Applications/
  # For Bun, replace $(npm root -g) with $(bun pm root -g)
  open -a AgentStatusIndicator
  ```

- **Windows**: create a Start Menu shortcut (npm root shown; for Bun use `$(bun pm root -g)`):

  ```powershell
  $exe = "$(npm root -g)\agent-status-indicator\bin\win32-x64\agent-status-indicator.exe"
  $ws = New-Object -ComObject WScript.Shell
  $lnk = $ws.CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\AgentStatusIndicator.lnk")
  $lnk.TargetPath = $exe
  $lnk.Save()
  ```

- **Linux**: curl writes the desktop entry automatically; for npm / Bun write it manually. The directory is `linux-x64` on x86_64 and `linux-arm64` on ARM64 / aarch64 (`ROOT="$(npm root -g)"`; Bun: `$(bun pm root -g)`):

  ```bash
  ROOT="$(npm root -g)"
  BIN="$ROOT/agent-status-indicator/bin/linux-x64/agent-status-indicator"
  mkdir -p ~/.local/share/applications
  cat > ~/.local/share/applications/agent-status-indicator.desktop <<EOF
  [Desktop Entry]
  Type=Application
  Name=AgentStatusIndicator
  Comment=AI coding agent tray monitor
  Exec=$BIN
  Terminal=false
  Categories=Utility;
  EOF
  ```

## Usage

```bash
agent-status-indicator
```

| Option | Meaning |
|---|---|
| `--version` / `-V` | Print the version (e.g. `agent-status-indicator 0.2.52-alpha.1`) without starting the tray |
| `--help` / `-h` | Print every option; an unknown option is refused with exit code 2 instead of falling through to the tray path (which aborts inside AppKit without an app bundle) |
| `--diagnose` | Print the detected agents, sessions and states without starting the tray |
| `--diagnose-deepseek-desktop` | Diagnose only the DeepSeek Harness desktop app: host process, `DSH_HOME`, conversations read, and the cold / steady timing of one cache scan |
| `--diagnose-usage [--usage-period day\|yesterday\|last7\|week\|month] [--render]` | Print the usage table as JSON; `--usage-period` selects the window (default day), `--render` prints the exact menu rows |
| `--debug-ui` | Write the tray UI state to `~/.agent-status-indicator-ui.json` |
| `--check-update` | Ask GitHub for the newest release and print the result without starting the tray |

### Sessions, states and notifications

- Click the tray icon to open the menu. Every row reads `Kind (project) · title` (just `Kind (project)` when the title is unknown; titles are truncated at 24 characters), ordered “waiting for confirmation → waiting for reply → working → ready”, with model, context, uptime and CPU/memory (`· CPU 12.5% · Memory 300M` — labelled so it cannot be confused with the token counts below). Clicking a live instance jumps to its terminal, browser session or DeepSeek Harness desktop window.
- Six-state lamps: waiting for confirmation is an amber ring with its centre dot; waiting for reply is a sharper orange version; working is the same ring in blue; ready is a green disc with a check; stopped is a plain grey disc; error is a red disc with an exclamation. Row text takes the lamp's colour, darkened in light and lifted in dark appearances, clearing 4.5:1 in both; the reply-wait text is one step brighter than the other darkened shades so it reads before ready green. The menu bar icon uses the same lamps; while an agent is live only its centre dot breathes on a two-second beat, with no change in size or colour. An empty list shows a hollow grey ring; an agent that is not running keeps its column and reads `--`.
- Notifications are off by default; enable them and choose waiting-for-confirmation, waiting-for-reply, completion and auto-confirmation-mode notifications in Settings → Notifications. Waiting reminders run at 0 / 60 / 180 s. “Turn finished” is a one-shot notice at the moment a row goes from working to ready and has no reminder stages.
- Settings includes nine display options (duration, model, context percentage / used / total, CPU, memory, token usage, stopped agents), language, start at login, DeepSeek browser tab reuse, and the DeepSeek Harness group (conversation-range submenu, session-jump switch, Accessibility grant entry). Every time the About panel opens it checks GitHub for a newer release: the button becomes “Update to x.y.z” and installing shows progress before restarting the app. “Get the alpha version” checks the alpha channel (pre-releases included) and has no key equivalent, so it never competes with the stable update button. The panel contains the icon, name, version, one-line description, update button, alpha link, Project Home / Report an Issue / Releases links, copyright and a centred Close button; links use the system link colour without underline, and every gap follows a 4px grid.
- Click the Claude context collector row in Settings to install or uninstall it. Installation configures Claude's `statusLine`, preserving and forwarding an existing command; uninstalling restores the previous configuration.
- Conversation display ranges are two independent settings: “ChatGPT / Cursor conversation range” (applies to hosted ChatGPT sessions and Cursor editor Composers) and “DeepSeek Harness → conversation range”. Each offers 15 minutes / 1 hour / 12 hours / 24 hours (default) / all and is persisted separately as `conversation_window` and `deepseek_desktop_window`; changing one never moves the other. Working, waiting-for-confirmation, waiting-for-reply and failed conversations always keep their row. CPU and memory are summed over a session's whole process tree (macOS reuses the existing `ps` `pcpu` / `rss` sample, Windows / Linux the refreshed `sysinfo` snapshot, with no extra process). A GUI host serving several sessions from one process — ChatGPT, the Cursor editor and the DeepSeek Harness desktop — reports host-level figures only; DeepSeek session rows show none, keeping the figures in the summary.

### DeepSeek Harness desktop

DeepSeek Harness desktop (Electron, `DeepSeek Harness.app`) hosts every open conversation in one process. The tray reads that profile's session projection cache (`DSH_HOME/storages/session_projcache/sessions`) and lists each conversation on its own row (title, project, model, context usage); the selected range keeps every conversation — there is no row cap. A terminal `dsh` process is read per project from `~/.dsh/sessions`; terminal and desktop forms are not distinguished: one conversation is always one row, and a click opens whichever of `dsh web` or the desktop window is driving it.

The projection cache cannot carry every signal, so the session event log supplies them: an unanswered confirmation prompt → waiting for confirmation; an unanswered question (a tool prompt, or a turn whose last assistant message ends with a question mark) → waiting for reply; a failed or disconnected turn → error; `approval: never` → auto-confirmation mode, with no repeated reminders. Waiting-for-confirmation, waiting-for-reply and failed conversations are listed first. The desktop projection uses unfinished `openStep` / `pendingCalls` for working, `userQuestions.active` / unanswered `ask_user_question` / a trailing assistant question for waiting for reply, and ready otherwise.

Clicking any row opens that conversation by the best capability available: (1) the native `dsh://session/<id>` route — upstream shells answer only `dsh://open` today, so this rung is version-gated and off by default; every row already carries that address, and allowing it later is one constant; (2) pressing the conversation's sidebar row through macOS Accessibility, verified by the window title; (3) bringing the window forward (`dsh://open`, which restores a minimised and recreates a closed window). Rung 2 needs a system grant, kept under Settings → DeepSeek Harness: the grant entry is clickable while missing (it first shows the system prompt, whose “Open System Settings” button leads to the pane); once granted the same row becomes “Open Accessibility Settings”, always available to return to the pane. The grant is requested only when the user actively asks for the feature: launching the tray prompts nothing, and clicking a conversation row never interrupts itself with a confirmation box. Only switching “Session-level jump” on without the grant, or clicking the permission entry, triggers it. macOS's system prompt is the only way to add the app to the Accessibility list and appears once per signature: the first ask is that prompt alone, later asks open the pane directly. Without the grant or when the conversation is missing, the click falls back to rung 3. Turning “Session-level jump” off pins rung 3.

### Token usage and cost

Below the session list is a **resource and usage table**: rows are `CPU`, `Memory`, `Input`, `Hit`, `Output` and `Cost`; columns are the row name, **Total**, then Claude / Codex / OpenCode / DeepSeek / Pi / Gemini / Grok / Cursor. Total sits next to the row name; header and `--` placeholders are lighter grey, the total is semibold and monospaced, and resource and usage rows share one set of column widths. CPU / memory are live process-tree values; usage rows use the selected window, switched by the `today / yesterday / last 7 days / this week / this month ▾` row. The top-level period title pins the current choice's local date range to its right, e.g. `Last 7 days  2026-12-12 – 2026-12-18`. `Input` includes cache reads and writes; `Hit` is the share of input served from cache (blank when input is zero; Cursor records no cache split, so its hit cell is `--` and stays out of the total hit rate); `Output` includes reasoning tokens. No data reads `--`. ChatGPT folds into the Codex column, sessions of one host are de-duplicated by process and keep CPU / memory in the summary only. An agent that is not running still keeps its column. CPU, memory and token usage have independent display switches; each switch controls both the table row and the same figure at the end of a session row (fresh installs and old configs start with CPU and memory off).

**Loaded on demand**: a scan runs only when the tray icon is hovered / clicked (an intent to open the menu), the period changes, token usage is switched back on, or Refresh is chosen. With the menu closed there is no polling; startup loads neither usage numbers nor the price catalog, and the price / exchange-rate refresh starts only after a real scan. (Linux AppIndicator reports no tray hover / click events, so it loads one snapshot at startup and later refreshes from menu actions.) While scanning, the footer gains a quiet “Loading usage…” (“Updating usage… showing the previous result” when an old snapshot exists); token and cost rows keep the old numbers but the whole block is drawn in secondary text (text-only menus add `…` in the first column), while CPU / memory stay normal. No usage ledger is written: only an in-memory per-day bucket cache invalidated by mtime and length, plus the DeepSeek event log read incrementally by complete zstd frame (it remembers the consumed offset, file identity / 8-byte anchor and counted `seq`; a truncated or rewritten file is re-read from the start, and only newly appended frames are decoded). Steady state takes about 2 ms.

| Agent | Data source | Attributed to |
|---|---|---|
| Codex | rollout `token_count` (differenced cumulative counter; thread totals also read from `state_*.sqlite`) | event timestamp |
| Claude Code | `usage` of each assistant transcript record (deduplicated by `message.id`) | record timestamp |
| Pi | `usage` / `cost` of each assistant session JSONL record (deduplicated by `responseId`) | record timestamp |
| OpenCode | one aggregate SQL query over the `message` table in `opencode.db` (includes real `cost`) | `time_created` |
| DeepSeek Harness | every `assistant/message.usage` in `~/.dsh/sessions/*/session-*/session.v4.jsonl.zstd` (model from `data.message.source.model`); without event logs falls back to projection cache `rows.tokenUsage.totals` | event timestamp (fallback: last active) |
| Gemini CLI | each `gemini` message's `tokens`: `input` + `tool` as input, `cached` as cache share, `output` + `thoughts` as output, `model` for pricing | record timestamp |
| Grok CLI | `turn_completed.usage` from `updates.jsonl` (deduplicated by `prompt_id`, `costUsdTicks` converted to money) | event timestamp |
| Cursor editor | each `bubbleId:*` `tokenCount` in `state.vscdb` (input / output, no cache or cost; model from the bubble / composer `modelName`) | message `createdAt` |
| Cursor CLI | `store.db` records no tokens, so the CLI contributes nothing to this column; CPU / memory still aggregate | — |

**Cost**: a positive recorded `cost` is used as-is (OpenCode, Pi, Grok). Pi writes `cost.total=0` when its own price table does not know the model; that zero is not a price and falls through to the models.dev estimate, unless `totalFromProvider` says the provider confirmed it is free. Anything without a cost is estimated from the model and four token buckets (uncached input, cache read, cache write, output) × public [models.dev](https://models.dev) prices; estimates carry `≈`, recorded amounts do not. The catalog is fetched from `https://models.dev/api.json` daily and cached at `agent-status-indicator/models-dev-prices.json` under the system cache directory (a failed fetch keeps the previous copy); the line under the table states the source and date. Lookup prefers the agent's provider (Claude Code → anthropic, Codex → openai, …), then the model family or canonical provider. Estimates use base token rates only — no tier / context surcharges, time-of-day discounts, search or other billing fees — and are not an account bill. Usage whose model or price cannot be matched stays `--`. `--diagnose-usage [--usage-period day|yesterday|last7|week|month] [--render]` prints the same table for checking against each agent's own `/stats`.

**Currency** follows the menu language: English USD `$`, Simplified Chinese CNY `¥`, Traditional Chinese TWD `NT$`, Japanese JPY `¥`, Korean KRW `₩`, Indonesian IDR `Rp`, Malay MYR `RM`, Vietnamese VND `₫`, Spanish / French / Italian / German EUR `€`, Russian RUB `₽`, Turkish TRY `₺`; symbol placement, decimal and thousands separators and minor units follow that language (yen, won, rupiah and dong have no decimals). Rates come from `https://open.er-api.com/v6/latest/USD`, refreshed daily and cached at `agent-status-indicator/fx-rates.json`; a failed refresh keeps the old table, and with no table at all the cell falls back to the recorded unit `US$` (`$` in English); the footer adds currency and rate date. Prices stay in models.dev USD, and the conversion uses public reference rates rather than billing rates.

## Uninstalling

Install channels are independent; remove only those you used:

| Channel | Uninstall |
|---|---|
| Homebrew | `brew uninstall DuRunzhe/agentindicator/agent-status-indicator` (stop the service first with `brew services stop agent-status-indicator` if used) |
| npm | `npm uninstall -g agent-status-indicator` |
| Bun | `bun remove -g agent-status-indicator` |
| curl | `rm -f ~/.local/bin/agent-status-indicator` (with a custom `PREFIX`, delete from that directory) |
| winget (once merged) | `winget uninstall --id DuRunzhe.AgentStatusIndicator` |

The in-app start-at-login option leaves a LaunchAgent behind: `launchctl bootout "gui/$(id -u)/com.agentstatusindicator.app" 2>/dev/null || true`, then `rm -f ~/Library/LaunchAgents/com.agentstatusindicator.app.plist`. Config files live at `~/Library/Application Support/agent-status-indicator/config.json` on macOS, `${XDG_CONFIG_HOME:-$HOME/.config}/agent-status-indicator/config.json` on Linux and `%APPDATA%\agent-status-indicator\config.json` on Windows; they can be removed — session files need no cleanup.

## Implementation

The core is a **Rust single-process app on the native `tray-icon` system tray**. Running the binary or `.app` directly needs no Node.js; npm / Bun entry points keep an additional Node wrapper process alive. Rationale: a WebView would add a renderer and tens to hundreds of MB, pure Swift could not share the Windows / Linux implementation, while Rust provides native menus, a single binary and low resident usage.

```text
system process table / Claude / Codex / Gemini / Grok / Cursor state DB /
OpenCode SQLite / DeepSeek processes and desktop cache
  └─> 2s incremental collector ─> state priority engine ─> native tray menu
                                                       ├─> native notifications
                                                       └─> terminal / browser / desktop focus
```

State priority: waiting for confirmation → waiting for reply → working → ready → stopped. Tool calls are paired by ID; only an unfinished `request_user_input` / `AskUserQuestion` counts as waiting for reply, while an explicit escalation or a complete terminal confirmation prompt counts as waiting for confirmation.

**Per-agent details**:

- **Gemini CLI, Grok CLI and Cursor CLI** share per-project session binding: each process binds its own session file, tool calls are paired by ID and an unfinished call counts as working. Gemini's `awaiting_approval` is read directly; Grok's `updates.jsonl` uses `pending_interaction` for waiting and `turn_completed` (optionally `error_kind`) for a finished turn; Cursor CLI (`cursor-agent`, also linked as `agent`) has no approval or error fields in `store.db`, so those states use tool pairing and process activity. Gemini / Grok have idle fallbacks after 5 / 1 minutes without new records, handing an open working turn back to process activity so an interrupted turn cannot stay “working” forever.
- **Cursor editor** reads `composerData:<id>` and `bubbleId:<id>:*` from `globalStorage/state.vscdb`: `status`, `generatingBubbleIds`, `modelConfig`, `contextTokensUsed` / `contextTokenLimit`, plus bubble text, tool status and `tokenCount` produce state, title, model, context and usage; `workspaceStorage/*/workspace.json` assigns the project, and the workspace header's `hasBlockingPendingActions` is the confirmation wait. One Electron process hosts every Composer, so rows share the host's CPU / memory; finished Composers share the **ChatGPT / Cursor conversation range** with hosted ChatGPT sessions.
- **Shared reasoning**: DeepSeek desktop and other event logs first classify event types into semantic roles (turn start/end, progress, failure, approval, question, inert, unknown) and feed a sequence-ordered timeline state machine, instead of hard-coding event names into decisions. Failure is a *position in the log*, not a latched flag: `retry >= maxRetries` on `llm/retry` records it, and only an event showing the conversation moved on clears it (`step/end` and `turn/end` deliberately do not — a failed turn closes itself and that is where an offline session stops; the fields come from the plugin's own retry budget). The log has no error event (`agent/error` is a live-bus signal, never persisted), so failures must be derived from retries. Unknown events are counted, not ignored: the table covers all 59 types in `dsh-session`'s official list, and `--diagnose-deepseek-desktop` reports each session's `unknownEvents`. Parsing tolerates format changes without taking the tray down, but every deviation — projection version, moved rows, unreadable JSON, a missing retry budget, an absent profile directory — counts toward format health and adds a grey alert row (e.g. “DeepSeek Harness profile changed (N)”); `scripts/verify-format-mutations.sh` exercises six upstream format mutations. Terminal and desktop readers share one implementation of the classification and timeline.

### Dependencies

| Dependency | Purpose | Extra resident processes |
|---|---:|---:|
| Rust std + `crossbeam-channel` | collector / UI decoupling | 0 |
| `tray-icon` + `winit` | native tray and event loop (macOS / Windows / Linux) | 0 |
| `sysinfo` | one-shot process-tree refresh | 0 |
| `serde_json` | incremental JSON / JSONL parsing | 0 |
| `zstd` | in-process streaming decode of DeepSeek's zstd-framed event logs | 0 |
| `objc2-user-notifications` | macOS `UNUserNotificationCenter` notifications and click callbacks | 0 |
| `windows` | Windows WinRT Toast notifications and foreground activation callbacks | 0 |
| `notify-rust` (zbus backend) | Linux Freedesktop D-Bus notifications and “open session” actions | 0 |

On Linux the desktop environment needs AppIndicator / StatusNotifier support (GNOME requires the AppIndicator extension); the official Linux binaries are built on Ubuntu 24.04 and share the glibc 2.39+ baseline across x86_64 and ARM64. Windows uses the notification area; macOS uses `NSStatusItem`.

### Performance acceptance targets

Measured with a release build, 10 active agents and ~1 GB of cumulative session logs:

| Metric | Target | Notes |
|---|---:|---|
| Steady-state RSS (macOS) | ≤ 35 MB | single binary without a resident interpreter / renderer |
| Idle average CPU | ≤ 0.5% | 2s collection, no per-second process spawning |
| P95 state-discovery latency | ≤ 2.5 s | currently ~2s polling |
| P95 tray-menu open | ≤ 50 ms | UI never waits on collection or disk reads |
| Steady-state disk writes | 0 B/s | state in memory; only config and the daily public price cache hit disk |
| Long-log per-round reads | appended bytes only | DeepSeek event logs use the consumed compressed offset + file identity / anchor to decode only new zstd frames |
| Desktop session scan | ≤ 3 ms | stat-only when unchanged; measured 0.03–0.10 ms, zero parses in steady state |
| Desktop per-conversation change | ≤ 15 ms | the projection cache is rewritten whole, 2–25 KB per session; measured ≈11 ms to parse |
| Install size | ≤ 15 MB (compressed) | single stripped + LTO binary |

These are acceptance targets; the current release workflow does not automate measurements or block releases that exceed them.

### Current status

- [x] Single-process native tray; multi-instance discovery for Claude / Codex / OpenCode / Gemini / Grok / Cursor / DeepSeek; process-tree activity detection, 2s async refresh and six-state model (including error); native dynamic menu, summary icon, npm / Homebrew release skeleton
- [x] One six-state lamp palette shared by the menu bar icon, session rows and empty list; row text takes the lamp colour
- [x] Byte-level incremental Claude / Codex transcript parsing, tool-ID pairing, model and context; OpenCode SQLite state, model and context
- [x] Gemini CLI: sessions under `~/.gemini/tmp/<project>/chats` located via `projects.json`, whole-object JSON and append-only JSONL, tool approval, model, context and usage
- [x] Grok CLI: sessions under `$GROK_HOME/sessions/<encoded-cwd>/<session>`, state from `turn_completed` / `pending_interaction`, title, model, context and usage
- [x] Cursor CLI: `~/.cursor/chats/<workspace>/<session>/store.db`, state by tool pairing, title and model (no token counts); Cursor editor: `composerData` / `bubbleId` in `state.vscdb`, plus title, project, model, context and bubble usage
- [x] DeepSeek projection / session state, waiting signals, model and context; DeepSeek Harness desktop: host-process recognition, per-conversation state, event-log waiting / error signals, auto-confirmation mode, conversation-range filtering (all kept, no row cap)
- [x] DeepSeek Harness desktop session-level jump: native `dsh://session/<id>` (version-gated) → Accessibility press of the sidebar row verified by window title → `dsh://open` window focus; Settings carries the switch and grant entry
- [ ] DeepSeek Harness native session route (blocked upstream: the shell handles only `dsh://open`; once it answers, set `NATIVE_ROUTE_MIN_VERSION` to that release)
- [x] Codex terminal confirmation screen and positive correction of background tasks
- [x] Native notifications for waiting states with 0 / 60 / 180 s reminders; clicking focuses the terminal or DeepSeek browser session; one-shot completion notification with its own switch
- [x] Precise Terminal / iTerm tab focus by TTY on macOS; macOS LaunchAgent, Windows Startup and Linux XDG autostart entries
- [x] Native settings menu, nine display options (including independent CPU / memory switches and the per-agent resource and usage table), macOS login-startup settings
- [x] Token usage table: per-agent input / hit, output, cost and total, with five periods, on-demand loading, estimates and currency conversion
- [ ] Precise focus of existing terminal windows on Windows / Linux (implemented: Windows restores and foregrounds the owning terminal window via Win32, Linux locates the terminal emulator window along the process tree; tick after on-device verification)

The current version is a runnable first-stage skeleton, not yet a full feature-parity release; the unchecked items above are the hard scope before `v1.0.0`.

## Development

```bash
bash scripts/build-release.sh                   # release build, remaps local paths
cargo test                                     # tests
cargo run --release                            # run the tray locally
cargo run --release -- --diagnose              # print detected agents / sessions / states without the tray
bash scripts/package-macos-app.sh              # package .app; ad-hoc signed unless ASI_SIGN_IDENTITY is set
ASI_SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" bash scripts/package-macos-app.sh
ASI_SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" ASI_TEAM_ID="TEAMID" ASI_NOTARY_PROFILE="AC_API_KEY" bash scripts/notarize-macos-app.sh
```

The last command signs, notarizes and staples; it requires configured notarytool credentials.

npm publishing prefers GitHub Actions Trusted Publishing (OIDC): once the `release.yml` workflow of GitHub repository `DuRunzhe/AgentIndicator` is allowed to run `npm publish` in the package's npmjs.com settings (Settings → Trusted Publisher), no long-lived token is needed (`package.json`'s `repository.url` must point at this repository, and the publish job obtains a short-lived credential through `id-token: write`). Until a trusted publisher is configured, the publish job falls back to the repository secret `NPM_TOKEN` (which needs publish access to this package) so a tagged release never ships without its npm package; once Trusted Publishing works the secret is no longer read and can be deleted.
