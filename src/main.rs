mod about;
mod agent_sessions;
mod browser_tabs;
mod claude_statusline;
mod codex_state;
mod config;
mod currency;
mod cursor;
mod cursor_desktop;
mod deepseek;
#[cfg(target_os = "macos")]
mod deepseek_ax;
mod deepseek_desktop;
mod deepseek_jump;
mod detector;
mod dialog;
mod focus;
mod gemini;
mod grok;
mod i18n;
mod instance_lock;
#[cfg(target_os = "macos")]
mod macos_menu_symbols;
mod macos_process;
mod model;
mod native_notifications;
mod notification_settings;
mod notifications;
mod opencode;
mod pi;
mod pricing;
mod session;
mod startup;
mod terminal;
mod timestamps;
mod update;
mod usage;
mod web;
mod xdg_utils;

use anyhow::Result;
use config::Config;
use crossbeam_channel::{bounded, unbounded, Receiver, Sender, TryRecvError};
use detector::Detector;
use model::{AgentInstance, AgentState};
use native_notifications::NotificationService;
use notifications::{NotificationAction, NotificationTracker};
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime},
};
use tray_icon::{
    menu::{
        Icon as MenuIcon, IconMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
    },
    Icon, TrayIcon, TrayIconBuilder,
};

use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::WindowId,
};

/// Every option this build accepts, so the usage text and the refusal cannot
/// drift away from what `main` actually reads.
const CLI_FLAGS: [&str; 11] = [
    "--claude-statusline",
    "--diagnose",
    "--with-drivers",
    "--diagnose-deepseek-desktop",
    "--diagnose-usage",
    "--usage-period",
    "--render",
    "--check-update",
    "--debug-ui",
    "--help",
    "--version",
];

const USAGE: &str = "\
AgentStatusIndicator - tray monitor for AI coding agents

Usage:
  agent-status-indicator [option]

Run without an option to start the tray. Every option below prints its result
and exits without starting it.

Options:
  --diagnose                    print the rows the tray would show, as JSON
  --with-drivers                add the dsh drivers found by --diagnose
  --diagnose-deepseek-desktop   explain how the desktop app and its profile were read
  --diagnose-usage              print the token usage table for one period
  --usage-period <period>       read day, week or month with --diagnose-usage
  --render                      draw the usage rows exactly as the tray shows them
  --check-update                report whether a newer release exists
  --debug-ui                    write the tray UI state to ~/.agent-status-indicator-ui.json
  --claude-statusline           collect Claude Code's statusline from stdin
  -h, --help                    print this help
  -V, --version                 print the version";

/// What the command line asks for.
///
/// An unrecognized option is its own answer rather than "start the tray": the
/// tray path needs a bundle and a window server, so a typo would abort inside
/// AppKit instead of explaining itself.
#[derive(Debug, Eq, PartialEq)]
enum CliRequest {
    Run,
    Version,
    Help,
    Unknown(String),
}

fn cli_request(arguments: &[String]) -> CliRequest {
    let mut unknown: Option<String> = None;
    for argument in arguments {
        match argument.as_str() {
            "--help" | "-h" => return CliRequest::Help,
            "--version" | "-V" => return CliRequest::Version,
            // LaunchServices hands an app launched from the Finder a process
            // serial number on older systems. It is not the user asking for
            // anything, so it must not be refused as a typo.
            value if value.starts_with("-psn_") => {}
            value if value.starts_with('-') && !CLI_FLAGS.contains(&value) => {
                unknown = Some(argument.clone());
            }
            _ => {}
        }
    }
    match unknown {
        Some(argument) => CliRequest::Unknown(argument),
        None => CliRequest::Run,
    }
}

/// Where a panic is recorded, next to the single-instance lock.
fn panic_log_path() -> Option<PathBuf> {
    dirs::cache_dir().map(|directory| directory.join("agent-status-indicator/panic.log"))
}

/// Keep a panic on disk as well as on stderr.
///
/// A tray that dies on Windows leaves nothing behind: the process is started
/// without a console (from the Start Menu, or by the autostart entry), so a
/// panic's message goes nowhere and all the user sees is the icon vanishing.
/// Writing the same text to the cache directory makes that reportable.
fn install_panic_log() {
    let path = panic_log_path();
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(path) = &path {
            let thread = std::thread::current();
            let name = thread.name().unwrap_or("unnamed");
            append_panic(path, &format!("[{name}] {info}\n"));
        }
        // The console output, when there is a console, is unchanged.
        default_hook(info);
    }));
}

fn append_panic(path: &std::path::Path, line: &str) {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

fn main() -> Result<()> {
    install_panic_log();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    // Answer the command line before any tray machinery exists. `--version`
    // and `--help` used to match nothing here, so they fell through to the
    // tray path, where a windowless process with no bundle aborts inside
    // AppKit (`--version` died with an uncaught NSException).
    match cli_request(&arguments) {
        CliRequest::Help => {
            println!("{USAGE}");
            return Ok(());
        }
        CliRequest::Version => {
            println!("agent-status-indicator {}", update::CURRENT_VERSION);
            return Ok(());
        }
        CliRequest::Unknown(argument) => {
            eprintln!("agent-status-indicator: unrecognized option '{argument}'");
            eprintln!("Try 'agent-status-indicator --help' for the options.");
            std::process::exit(2);
        }
        CliRequest::Run => {}
    }
    if arguments
        .iter()
        .any(|argument| argument == "--claude-statusline")
    {
        claude_statusline::collect_from_stdin();
        return Ok(());
    }
    if arguments.iter().any(|argument| argument == "--diagnose") {
        let mut detector = Detector::new();
        let rows = detector.scan();
        println!("{}", serde_json::to_string_pretty(&rows)?);
        // The `dsh` CLI drivers the scan found, so a row that navigates to the
        // wrong place can be explained.
        if arguments
            .iter()
            .any(|argument| argument == "--with-drivers")
        {
            eprintln!(
                "{}",
                serde_json::to_string_pretty(&detector::drivers_json())?
            );
        }
        return Ok(());
    }
    // Why the DeepSeek Harness desktop application is or is not being reported:
    // the process it was recognized as, the profile it points at, and the
    // conversations read from that profile's projection cache.
    if arguments
        .iter()
        .any(|argument| argument == "--diagnose-deepseek-desktop")
    {
        println!(
            "{}",
            serde_json::to_string_pretty(&detector::diagnose_deepseek_desktop())?
        );
        return Ok(());
    }
    // The token table's own numbers, for checking them against what each agent
    // reports for itself: `--diagnose-usage [--usage-period week|month]`.
    if arguments
        .iter()
        .any(|argument| argument == "--diagnose-usage")
    {
        let period = arguments
            .iter()
            .position(|argument| argument == "--usage-period")
            .and_then(|index| arguments.get(index + 1))
            .map(|value| usage::Period::from_key(value))
            .unwrap_or(usage::Period::Day);
        let snapshot = usage::scan(period);
        if arguments.iter().any(|argument| argument == "--render") {
            // The printed table is documented to match the menu word for word,
            // and the cost row's currency follows the saved language, so the
            // language has to be applied before anything is formatted.
            i18n::set_locale(&Config::load().locale);
            // The menu rows exactly as the tray would show them: the selector's
            // title followed by its choices.
            println!(
                "{}",
                usage_period_title_text(snapshot.period, SystemTime::now())
            );
            for line in usage_period_lines(snapshot.period) {
                println!("{line}");
            }
            // The printed table is the token block alone: `--diagnose-usage`
            // exists to check those numbers, and the two resource rows would
            // need a live process sample to mean anything.
            let config = Config {
                show_cpu: false,
                show_memory: false,
                show_usage: true,
                ..Config::default()
            };
            for line in table_lines(&usage_table(&[], &snapshot, &config)) {
                println!("{line}");
            }
            println!("{}", cost_note(&snapshot));
        } else {
            println!("{}", serde_json::to_string_pretty(&snapshot)?);
        }
        return Ok(());
    }
    if arguments
        .iter()
        .any(|argument| argument == "--check-update")
    {
        match update::check() {
            update::CheckOutcome::UpToDate => {
                println!("up to date ({})", update::CURRENT_VERSION)
            }
            update::CheckOutcome::Available(version) => println!("update available: {version}"),
            update::CheckOutcome::Failed(error) => println!("check failed: {error}"),
        }
        return Ok(());
    }
    let debug_ui = arguments.iter().any(|argument| argument == "--debug-ui");
    let instance_lock = match instance_lock::acquire()? {
        Some(lock) => lock,
        None => {
            eprintln!("AgentStatusIndicator is already running.");
            return Ok(());
        }
    };
    // The Linux tray backend builds GTK menus through muda and expects the
    // toolkit to be up already; without this the first menu panics with "GTK
    // has not been initialized". Every command-line path above returns before
    // this point, so `--diagnose` still works without a display.
    #[cfg(target_os = "linux")]
    if let Err(error) = gtk::init() {
        eprintln!("agent-status-indicator: cannot start the tray: {error}");
        eprintln!("A graphical session with GTK 3 is required (DISPLAY or WAYLAND_DISPLAY).");
        std::process::exit(1);
    }
    // If Claude Code's statusline still points at a collector installed by an
    // earlier channel, re-point it at this executable so a fresh npm/Homebrew/
    // curl install takes over without a manual menu action.
    claude_statusline::auto_repoint_if_stale();
    let (refresh_tx, refresh_rx) = bounded(1);
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let event_proxy = event_loop.create_proxy();
    let latest_snapshot = Arc::new(Mutex::new(None));
    let worker_snapshot = Arc::clone(&latest_snapshot);
    thread::spawn(move || {
        let mut detector = Detector::new();
        loop {
            // Keep just the newest state while AppKit is handling a menu action.
            // The UI never replays stale snapshots after it becomes available.
            *worker_snapshot.lock().expect("snapshot lock") = Some(detector.scan());
            if event_proxy.send_event(UserEvent::Scan).is_err() {
                break;
            }
            // Match the reference monitor's full detection cadence. Tray animation
            // remains independent and updates on the UI event loop.
            match refresh_rx.recv_timeout(Duration::from_secs(2)) {
                // A restart rebuilds every analyzer and re-reads the config.
                Ok(WorkerCommand::Restart) => detector = Detector::new(),
                Ok(WorkerCommand::DeepSeekDesktopWindow(window)) => {
                    detector.set_deepseek_desktop_window(window);
                }
                Ok(WorkerCommand::ConversationWindow(window)) => {
                    detector.set_conversation_window(window);
                }
                Ok(WorkerCommand::Refresh) | Err(_) => {}
            }
        }
    });
    let mut app = App::new(
        refresh_tx,
        latest_snapshot,
        debug_ui,
        instance_lock,
        event_loop.create_proxy(),
    );
    event_loop.run_app(&mut app)?;
    if let Some(executable) = app.take_restart_target() {
        // Release the single-instance lock before the replacement starts.
        drop(app);
        update::restart(&executable);
    }
    Ok(())
}

struct App {
    _instance_lock: fs::File,
    refresh_tx: Sender<WorkerCommand>,
    latest_snapshot: Arc<Mutex<Option<Vec<AgentInstance>>>>,
    debug_ui: bool,
    action_tx: Sender<ActionResult>,
    action_rx: Receiver<ActionResult>,
    action_busy: bool,
    tray: Option<TrayIcon>,
    current: Vec<AgentInstance>,
    notifications: NotificationTracker,
    notification_service: NotificationService,
    notification_action_rx: Receiver<NotificationAction>,
    notification_permission_tx: Sender<bool>,
    notification_permission_rx: Receiver<bool>,
    pending_notification_test: bool,
    /// Recomputes the token table in the background; the menu only reads it.
    usage: usage::Worker,
    config: Config,
    menu: Option<MenuView>,
    #[cfg(target_os = "macos")]
    macos_menu_symbols: macos_menu_symbols::SymbolCache,
    animation: Animation,
    last_updated: Option<std::time::SystemTime>,
    last_locale_check: Instant,
    about: Option<about::AboutPanel>,
    update_panel: Option<about::UpdatePanel>,
    update_rx: Option<Receiver<update::Message>>,
    pending_update: Option<String>,
    restart_target: Option<PathBuf>,
}

enum UserEvent {
    Scan,
    /// A fresh token table is available in [`App::usage`].
    Usage,
}
enum WorkerCommand {
    Refresh,
    Restart,
    ConversationWindow(Option<Duration>),
    DeepSeekDesktopWindow(Option<Duration>),
}

/// Whether a tray mouse event is a likely precursor to viewing the menu.
///
/// There is no portable menu-open callback in `tray-icon`: macOS opens the
/// menu on mouse-down, Windows opens it after mouse-up, and Linux AppIndicator
/// does not report tray clicks at all. Hovering the icon precedes a click on
/// macOS/Windows, so it is the earliest demand signal; a normal click still
/// wakes the worker on the remaining platforms that report it. A menu selection
/// is caught separately as a last-resort demand signal.
fn tray_event_wants_usage(event: &tray_icon::TrayIconEvent) -> bool {
    use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

    match event {
        TrayIconEvent::Enter { .. } => true,
        TrayIconEvent::Click {
            button,
            button_state,
            ..
        } => {
            let opens_menu = if cfg!(target_os = "macos") {
                MouseButtonState::Down
            } else {
                MouseButtonState::Up
            };
            *button_state == opens_menu && matches!(button, MouseButton::Left | MouseButton::Right)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tray_demand_tests {
    use super::*;
    use tray_icon::{MouseButton, MouseButtonState, Rect, TrayIconEvent, TrayIconId};

    fn click(button: MouseButton, button_state: MouseButtonState) -> TrayIconEvent {
        TrayIconEvent::Click {
            id: TrayIconId::new("test"),
            position: tray_icon::dpi::PhysicalPosition::new(0.0, 0.0),
            rect: Rect::default(),
            button,
            button_state,
        }
    }

    #[test]
    fn tray_events_wake_usage_only_for_events_that_precede_opening_the_menu() {
        assert!(tray_event_wants_usage(&TrayIconEvent::Enter {
            id: TrayIconId::new("test"),
            position: tray_icon::dpi::PhysicalPosition::new(0.0, 0.0),
            rect: Rect::default(),
        }));
        let down = click(MouseButton::Left, MouseButtonState::Down);
        let up = click(MouseButton::Left, MouseButtonState::Up);
        if cfg!(target_os = "macos") {
            assert!(tray_event_wants_usage(&down));
            assert!(!tray_event_wants_usage(&up));
        } else {
            assert!(!tray_event_wants_usage(&down));
            assert!(tray_event_wants_usage(&up));
        }
        assert!(!tray_event_wants_usage(&click(
            MouseButton::Middle,
            MouseButtonState::Up
        )));
    }
}

enum ActionResult {
    BrowserTabs(bool),
    ClaudeStatusLine {
        /// The row showed "uninstall", so this run removed the collector.
        uninstall: bool,
        result: Result<(), String>,
    },
    /// Linux only: the xdg-utils row finished (or failed) behind the menu.
    #[cfg(target_os = "linux")]
    XdgUtils {
        uninstall: bool,
        result: Result<(), xdg_utils::Failure>,
    },
    Finished,
}

struct Animation {
    state: AgentState,
    frame: usize,
    changed_at: Instant,
}

impl Default for Animation {
    fn default() -> Self {
        Self {
            state: AgentState::Stopped,
            frame: 0,
            changed_at: Instant::now(),
        }
    }
}

struct MenuView {
    menu: Menu,
    signature: Vec<(u32, AgentState)>,
    /// One row per visible session. These carry the state lamp as their leading
    /// image, which is why they are `IconMenuItem`s: a state change rebuilds the
    /// menu (it is part of [`Self::signature`]), so the image is only ever
    /// handed over when the row is created.
    instances: Vec<IconMenuItem>,
    /// The resource and usage table: a header row and one row per metric. Empty
    /// when both display options are off.
    table: Vec<IconMenuItem>,
    /// The period selector above the token table. It is a submenu like
    /// Settings: hovering opens the five choices, and its own title echoes the
    /// selected period. Absent when the table is off.
    usage_period: Option<Submenu>,
    /// The five rows inside [`Self::usage_period`], so their marks can follow
    /// the selection.
    usage_period_rows: Vec<MenuItem>,

    notifications: IconMenuItem,
    notification_preferences: Vec<IconMenuItem>,
    test_notification: IconMenuItem,
    startup: IconMenuItem,
    display: Vec<IconMenuItem>,
    browser_tabs: IconMenuItem,
    claude_statusline: IconMenuItem,
    /// Linux only: the row that installs or removes `xdg-utils`, the one
    /// runtime dependency the installer cannot check for itself.
    #[cfg(target_os = "linux")]
    xdg_utils: MenuItem,
    /// The state each row of [`Self::icon_items`] was last drawn with. A row
    /// only gets a new icon when its setting actually changed: every icon
    /// handed to the native menu is a fresh bitmap, and re-rasterising all of
    /// them on each two-second refresh is what exhausted the Windows build's
    /// GDI handles (which then killed the tray).
    icon_states: Vec<bool>,
}

impl MenuView {
    /// The rows whose leading icon mirrors an on/off setting, in the order
    /// [`icon_row_states`] lists their states.
    fn icon_items(&self) -> Vec<&IconMenuItem> {
        let mut items: Vec<&IconMenuItem> = Vec::with_capacity(19);
        items.push(&self.notifications);
        items.extend(self.notification_preferences.iter());
        items.push(&self.browser_tabs);
        items.push(&self.startup);
        items.push(&self.claude_statusline);
        items.extend(self.display.iter());
        items
    }
}

/// The on/off state each row of [`MenuView::icon_items`] should show, in the
/// same order as that method returns the rows.
fn icon_row_states(config: &Config, startup_enabled: bool, claude_installed: bool) -> Vec<bool> {
    let mut states = Vec::with_capacity(19);
    states.push(config.notifications_enabled);
    states.extend(
        notification_preferences(config)
            .iter()
            .map(|(_, _, enabled)| *enabled),
    );
    states.push(config.browser_tab_reuse);
    states.push(startup_enabled);
    states.push(claude_installed);
    states.extend(
        display_settings()
            .iter()
            .map(|(key, _)| config_value(config, key)),
    );
    states
}

/// Push a new leading icon to the setting rows whose state changed, and leave
/// the rest untouched. Each icon is a freshly rasterised bitmap in the native
/// menu; on Windows `muda` keeps every bitmap it is handed, so repainting all
/// nineteen rows on every refresh grows the process's GDI handle count until
/// `CreateIcon` starts failing (which used to take the tray down with it).
fn apply_toggle_icons(
    config: &Config,
    menu: &mut MenuView,
    startup_enabled: bool,
    claude_installed: bool,
) {
    let states = icon_row_states(config, startup_enabled, claude_installed);
    let mut applied = std::mem::take(&mut menu.icon_states);
    applied.resize(states.len(), false);
    for (index, (item, enabled)) in menu.icon_items().into_iter().zip(&states).enumerate() {
        if applied[index] == *enabled {
            continue;
        }
        #[cfg(not(target_os = "macos"))]
        match menu_toggle_icon(*enabled) {
            Some(icon) => item.set_icon(Some(icon)),
            // No bitmap available (out of GDI handles, or a headless session).
            // Keep the icon already on the row and retry on the next rebuild
            // instead of taking the tray down with a panic.
            None => continue,
        }
        #[cfg(target_os = "macos")]
        let _ = item;
        applied[index] = *enabled;
    }
    menu.icon_states = applied;
}

impl App {
    fn new(
        refresh_tx: Sender<WorkerCommand>,
        latest_snapshot: Arc<Mutex<Option<Vec<AgentInstance>>>>,
        debug_ui: bool,
        instance_lock: fs::File,
        usage_proxy: EventLoopProxy<UserEvent>,
    ) -> Self {
        let config = Config::load();
        i18n::set_locale(&config.locale);
        // No permission prompt here. Launching the tray is not a request to jump
        // to a conversation, so the ask belongs to the two clicks that are:
        // turning the switch on, and pressing the row that leads to the pane.
        let usage = usage::Worker::spawn(config.usage_period(), config.show_usage, move || {
            let _ = usage_proxy.send_event(UserEvent::Usage);
        });
        // The tray menu has no cross-platform "will open" callback. The mouse
        // entering the icon and the click that opens the menu are the earliest
        // reliable signs of intent, so they wake the worker directly on the
        // thread that receives the event instead of waiting for a timer.
        let tray_usage = usage.clone();
        tray_icon::TrayIconEvent::set_event_handler(Some(move |event| {
            if tray_event_wants_usage(&event) {
                tray_usage.request_refresh();
            }
        }));
        // Linux's libappindicator backend sends no tray click or hover events.
        // Load the table once at startup so opening the menu there is not an
        // empty "no data" screen; later updates still come from menu
        // selections (period, Refresh, toggles) rather than a background timer.
        #[cfg(target_os = "linux")]
        usage.request_refresh();
        let (action_tx, action_rx) = unbounded();
        let (notification_action_tx, notification_action_rx) = unbounded();
        let (notification_permission_tx, notification_permission_rx) = unbounded();
        Self {
            _instance_lock: instance_lock,
            refresh_tx,
            latest_snapshot,
            debug_ui,
            action_tx,
            action_rx,
            action_busy: false,
            tray: None,
            current: vec![],
            notifications: NotificationTracker::default(),
            notification_service: NotificationService::new(notification_action_tx),
            notification_action_rx,
            notification_permission_tx,
            notification_permission_rx,
            pending_notification_test: false,
            usage,
            config,
            menu: None,
            #[cfg(target_os = "macos")]
            macos_menu_symbols: macos_menu_symbols::SymbolCache::default(),
            animation: Animation::default(),
            last_updated: None,
            last_locale_check: Instant::now(),
            about: None,
            update_panel: None,
            update_rx: None,
            pending_update: None,
            restart_target: None,
        }
    }
    /// Draw the resource rows and the token rows with tab stops, so their
    /// columns line up whatever the menu font does with a localized label.
    #[cfg(target_os = "macos")]
    fn apply_table_fonts(&self) {
        let Some(menu) = &self.menu else {
            return;
        };
        if let Some(anchor) = menu.table.first() {
            let snapshot = self.usage.snapshot();
            let stale = self.usage.is_loading() && snapshot.has_data;
            let rows = usage_table_with_state(&self.current, &snapshot, &self.config, stale);
            macos_menu_symbols::apply_table(&menu.menu, anchor.id(), &rows);
        }
        // The row text takes the colour of its lamp, darkened on a light menu.
        // `set_text` clears an attributed title, so this has to run after every
        // text refresh, which is why it lives here rather than in `create_menu`.
        let colors: Vec<[u8; 3]> = visible_instances(&self.current, &self.config)
            .map(|instance| state_text_color(instance.state))
            .collect();
        macos_menu_symbols::apply_row_colors(&menu.menu, &colors);
    }
    /// Text of the five period rows, in menu order. The date range lives on
    /// the top-level submenu title instead, so it stays visible while the
    /// submenu is closed. macOS gets the text without the radio mark because
    /// its rows carry a check-mark symbol instead.
    fn usage_period_texts(&self) -> Vec<String> {
        let selected = self.config.usage_period();
        usage::Period::ALL
            .iter()
            .map(|period| {
                #[cfg(target_os = "macos")]
                {
                    let _ = selected;
                    period.label().to_owned()
                }
                #[cfg(not(target_os = "macos"))]
                {
                    usage_period_row(*period, *period == selected)
                }
            })
            .collect()
    }

    /// The submenu's own title: the period it echoes. Loading is shown quietly
    /// in the footer instead of replacing this label with an animated spinner.
    fn usage_period_title(&self) -> String {
        usage_period_title_text(self.config.usage_period(), SystemTime::now())
    }

    fn rebuild(&mut self) {
        let signature: Vec<_> = visible_instances(&self.current, &self.config)
            .map(|instance| (instance.pid, instance.state))
            .collect();
        let needs_native_menu = self
            .menu
            .as_ref()
            .is_none_or(|menu| menu.signature != signature);
        if needs_native_menu {
            let menu = self.create_menu(signature);
            #[cfg(target_os = "macos")]
            self.macos_menu_symbols.apply(&menu.menu, &self.config);
            if let Some(tray) = &self.tray {
                // A new root NSMenu avoids AppKit retaining titles from the prior
                // status-item menu after a resumed session changes state.
                tray.set_menu(Some(Box::new(menu.menu.clone())));
            } else {
                let title = summary(&self.current);
                let mut builder = TrayIconBuilder::new()
                    .with_menu(Box::new(menu.menu.clone()))
                    .with_tooltip(&title)
                    .with_title(&title);
                if let Some(icon) = status_icon(summary_state(&self.current), 0) {
                    builder = builder.with_icon(icon);
                }
                self.tray = builder.build().ok();
            }
            self.menu = Some(menu);
            self.update_tray_status(true);
            #[cfg(target_os = "macos")]
            self.apply_table_fonts();
            return;
        }
        // Built before the menu is borrowed: the labels depend on the worker's
        // loading flag, which needs an immutable borrow of the app.
        let usage_period_texts = self.usage_period_texts();
        let usage_period_title = self.usage_period_title();
        if let Some(menu) = &mut self.menu {
            for (item, instance) in menu
                .instances
                .iter()
                .zip(visible_instances(&self.current, &self.config))
            {
                item.set_text(format_instance(instance, &self.config));
                item.set_enabled(!instance.informational && instance.state != AgentState::Stopped);
            }
            if !menu.table.is_empty() {
                let snapshot = self.usage.snapshot();
                let loading = self.usage.is_loading();
                let rows = usage_table_with_state(
                    &self.current,
                    &snapshot,
                    &self.config,
                    loading && snapshot.has_data,
                );
                let mut lines = table_lines(&rows);
                if self.config.show_usage {
                    lines.push(usage_footer(&snapshot, loading));
                }
                for (item, text) in menu.table.iter().zip(lines) {
                    item.set_text(text);
                }
                if let Some(period) = &menu.usage_period {
                    period.set_text(usage_period_title.clone());
                }
                for (item, text) in menu.usage_period_rows.iter().zip(&usage_period_texts) {
                    item.set_text(text.clone());
                }
            }
            menu.notifications
                .set_text(notification_action_label(self.config.notifications_enabled));
            for (item, (_, label, enabled)) in menu
                .notification_preferences
                .iter()
                .zip(notification_preferences(&self.config))
            {
                item.set_enabled(self.config.notifications_enabled);
                item.set_text(toggle_label(enabled, label));
            }
            menu.browser_tabs
                .set_text(browser_tab_action_label(self.config.browser_tab_reuse));
            let startup_enabled = startup::is_enabled();
            menu.startup.set_text(startup_action_label(startup_enabled));
            menu.notifications.set_enabled(!self.action_busy);
            menu.test_notification
                .set_enabled(self.config.notifications_enabled && !self.action_busy);
            menu.browser_tabs.set_enabled(!self.action_busy);
            // The Claude row toggles between install and uninstall, so its
            // label, icon, and macOS symbol depend on the live collector state.
            let claude_installed = claude_statusline::is_installed();
            menu.claude_statusline
                .set_text(claude_action_label(claude_installed));
            menu.claude_statusline.set_enabled(!self.action_busy);
            // The dependency is queried on every refresh: it can appear or
            // vanish outside the app (a package manager run in a terminal).
            #[cfg(target_os = "linux")]
            {
                menu.xdg_utils
                    .set_text(xdg_utils::action_label(xdg_utils::is_installed()));
                menu.xdg_utils.set_enabled(!self.action_busy);
            }
            menu.startup.set_enabled(!self.action_busy);
            for (item, (key, label)) in menu.display.iter().zip(display_settings()) {
                item.set_text(toggle_label(config_value(&self.config, key), label));
            }
            apply_toggle_icons(&self.config, menu, startup_enabled, claude_installed);
            #[cfg(target_os = "macos")]
            self.macos_menu_symbols
                .apply_if_settings_changed(&menu.menu, &self.config);
            self.update_tray_status(false);
        }
        // Re-applied after the text changes: the tab stops belong to the rows as
        // they are drawn now.
        #[cfg(target_os = "macos")]
        self.apply_table_fonts();
    }

    fn create_menu(&self, signature: Vec<(u32, AgentState)>) -> MenuView {
        let menu = Menu::new();
        // Read once per menu: these two drive both a row's icon and its label,
        // and the recorded icon state has to be the one the rows were built
        // with so the first refresh after this one is a no-op.
        let startup_enabled = startup::is_enabled();
        let claude_installed = claude_statusline::is_installed();
        let icon_states = icon_row_states(&self.config, startup_enabled, claude_installed);
        let mut instance_items = Vec::new();
        let visible: Vec<_> = visible_instances(&self.current, &self.config).collect();
        for instance in &visible {
            let id = format!("focus:{}", instance.key);
            let item = IconMenuItem::with_id(
                id,
                format_instance(instance, &self.config),
                !instance.informational && instance.state != AgentState::Stopped,
                state_menu_icon(instance.state),
                None,
            );
            let _ = menu.append(&item);
            instance_items.push(item);
        }
        if visible.is_empty() {
            let item = IconMenuItem::new(i18n::text("no_agents"), false, idle_menu_icon(), None);
            let _ = menu.append(&item);
        }
        // One table below the sessions: the period switch (when the
        // token table is on), then a header row and one row per metric. Every
        // row carries a blank image so its text starts on the same column as
        // the session rows above it.
        let mut table_rows: Vec<IconMenuItem> = Vec::new();
        let mut usage_period_items = Vec::new();
        let mut usage_period_menu = None;
        let snapshot = self.usage.snapshot();
        let loading = self.usage.is_loading();
        let table = usage_table_with_state(
            &self.current,
            &snapshot,
            &self.config,
            loading && snapshot.has_data,
        );
        if table.len() > 1 {
            let _ = menu.append(&PredefinedMenuItem::separator());
            if self.config.show_usage {
                let period_menu = Submenu::new(self.usage_period_title(), true);
                for (period, text) in usage::Period::ALL.iter().zip(self.usage_period_texts()) {
                    let item = MenuItem::with_id(
                        format!("usage_period:{}", period.key()),
                        text,
                        true,
                        None,
                    );
                    let _ = period_menu.append(&item);
                    usage_period_items.push(item);
                }
                let _ = menu.append(&period_menu);
                usage_period_menu = Some(period_menu);
            }
            let blank = blank_menu_icon();
            for text in table_lines(&table) {
                let item = IconMenuItem::new(text, false, blank.clone(), None);
                let _ = menu.append(&item);
                table_rows.push(item);
            }
            if self.config.show_usage {
                let item =
                    IconMenuItem::new(usage_footer(&snapshot, loading), false, blank.clone(), None);
                let _ = menu.append(&item);
                table_rows.push(item);
            }
        }
        let _ = menu.append(&PredefinedMenuItem::separator());
        let settings = Submenu::new(i18n::menu("settings"), true);
        let startup_menu = Submenu::new(i18n::menu("startup"), startup::is_supported());
        let startup_item = IconMenuItem::with_id(
            "startup",
            startup_action_label(startup_enabled),
            startup::is_supported(),
            menu_toggle_icon(startup_enabled),
            None,
        );
        let _ = startup_menu.append(&startup_item);
        let _ = startup_menu.append(&MenuItem::with_id(
            "open_login_settings",
            i18n::menu("login"),
            cfg!(target_os = "macos"),
            None,
        ));
        let _ = settings.append(&startup_menu);
        let notification_menu = Submenu::new(i18n::menu("notifications"), true);
        let notification_item = IconMenuItem::with_id(
            "notifications",
            notification_action_label(self.config.notifications_enabled),
            true,
            menu_toggle_icon(self.config.notifications_enabled),
            None,
        );
        let _ = notification_menu.append(&notification_item);
        let mut notification_preference_items = Vec::new();
        for (key, label, enabled) in notification_preferences(&self.config) {
            // The reference menu only exposes notification options after the
            // master switch is on; mirror that by graying the type rows out.
            let item = IconMenuItem::with_id(
                format!("notification_preference:{key}"),
                toggle_label(enabled, label),
                self.config.notifications_enabled,
                menu_toggle_icon(enabled),
                None,
            );
            let _ = notification_menu.append(&item);
            notification_preference_items.push(item);
        }
        let test_notification = IconMenuItem::with_id(
            "test_notification",
            i18n::menu("test_notification"),
            self.config.notifications_enabled,
            menu_symbol_menu_icon([0, 122, 255]),
            None,
        );
        let _ = notification_menu.append(&test_notification);
        let _ = notification_menu.append(&MenuItem::with_id(
            "open_notification_settings",
            i18n::text("open_notifications"),
            cfg!(target_os = "macos"),
            None,
        ));
        let _ =
            notification_menu.append(&MenuItem::new(i18n::text("notification_app"), false, None));
        let _ = settings.append(&notification_menu);
        let browser_menu = Submenu::new(i18n::menu("browser"), cfg!(target_os = "macos"));
        let browser_tabs = IconMenuItem::with_id(
            "browser_tabs",
            browser_tab_action_label(self.config.browser_tab_reuse),
            cfg!(target_os = "macos"),
            menu_toggle_icon(self.config.browser_tab_reuse),
            None,
        );
        let _ = browser_menu.append(&browser_tabs);
        let _ = browser_menu.append(&MenuItem::with_id(
            "open_automation_settings",
            i18n::menu("automation"),
            cfg!(target_os = "macos"),
            None,
        ));
        let _ = browser_menu.append(&MenuItem::new(i18n::menu("permission"), false, None));
        let _ = settings.append(&browser_menu);
        let claude_statusline = IconMenuItem::with_id(
            "claude_statusline",
            claude_action_label(claude_installed),
            true,
            menu_toggle_icon(claude_installed),
            None,
        );
        let _ = settings.append(&claude_statusline);
        // Linux only: one runtime dependency the app cannot ship itself. The
        // row lives beside the other rows that change the system, and flips
        // between install and uninstall exactly like the collector row above.
        #[cfg(target_os = "linux")]
        let xdg_utils = {
            let item = MenuItem::with_id(
                "xdg_utils",
                xdg_utils::action_label(xdg_utils::is_installed()),
                !self.action_busy,
                None,
            );
            let _ = settings.append(&item);
            item
        };
        // Two independent ranges: the hosted (ChatGPT) conversations and the
        // DeepSeek Harness desktop conversations have different lifetimes, so
        // one setting cannot serve both.
        let conversation_menu = Submenu::new(i18n::menu("chatgpt_window"), true);
        for (key, _) in config::CONVERSATION_WINDOWS {
            let _ = conversation_menu.append(&IconMenuItem::with_id(
                format!("conversation_window:{key}"),
                i18n::conversation_window_label(key),
                true,
                menu_toggle_icon(self.config.conversation_window == key),
                None,
            ));
        }
        let _ = settings.append(&conversation_menu);
        // Everything about DeepSeek Harness lives under one group: the range that
        // decides which conversations get a row, the switch that decides how deep
        // a click reaches, and the system permission that switch depends on. The
        // range stays a submenu so the group does not open as a list of five
        // durations beside three unrelated rows.
        let deepseek_menu = Submenu::new(i18n::menu("deepseek"), true);
        let deepseek_range = Submenu::new(i18n::menu("deepseek_window"), true);
        for (key, _) in config::CONVERSATION_WINDOWS {
            let _ = deepseek_range.append(&IconMenuItem::with_id(
                format!("deepseek_window:{key}"),
                i18n::conversation_window_label(key),
                true,
                menu_toggle_icon(self.config.deepseek_desktop_window == key),
                None,
            ));
        }
        let _ = deepseek_menu.append(&deepseek_range);
        let _ = deepseek_menu.append(&PredefinedMenuItem::separator());
        let session_jump = IconMenuItem::with_id(
            "session_jump",
            session_jump_label(self.config.deepseek_session_jump),
            true,
            menu_toggle_icon(self.config.deepseek_session_jump),
            None,
        );
        let _ = deepseek_menu.append(&session_jump);
        // The permission is the only part the app cannot grant itself. One row
        // carries both jobs: it states what is missing and performs the ask, and
        // when the grant exists it stays as the plain way back to that pane —
        // a row that vanished after granting left the user with no way to find
        // the setting again.
        let capabilities = crate::deepseek_jump::Capabilities::probe();
        if cfg!(target_os = "macos") {
            let label = if !capabilities.accessibility && self.config.deepseek_session_jump {
                i18n::text("accessibility_permission")
            } else {
                i18n::text("accessibility_settings")
            };
            let _ = deepseek_menu.append(&MenuItem::with_id(
                "open_accessibility_settings",
                label,
                true,
                None,
            ));
            // Verifying the feature must not need a log file or a second pair of
            // eyes: one row runs the real ladder against a live conversation and
            // says which rung it reached.
            let _ = deepseek_menu.append(&MenuItem::with_id(
                "test_session_jump",
                i18n::text("test_session_jump"),
                self.config.deepseek_session_jump,
                None,
            ));
        }
        let _ = settings.append(&deepseek_menu);
        let language_menu = Submenu::new(i18n::menu("language"), true);
        for value in i18n::LANGUAGES {
            let selected = self.config.locale == value;
            let _ = language_menu.append(&IconMenuItem::with_id(
                format!("locale:{value}"),
                i18n::language_name(value),
                true,
                menu_toggle_icon(selected),
                None,
            ));
        }
        let _ = settings.append(&language_menu);
        let display_menu = Submenu::new(i18n::menu("display"), true);
        let mut display_items = Vec::new();
        for (key, label) in display_settings() {
            let item = IconMenuItem::with_id(
                format!("display:{key}"),
                toggle_label(config_value(&self.config, key), label),
                true,
                menu_toggle_icon(config_value(&self.config, key)),
                None,
            );
            let _ = display_menu.append(&item);
            display_items.push(item);
        }
        let _ = settings.append(&display_menu);
        let _ = menu.append(&settings);
        let _ = menu.append(&MenuItem::new(
            &last_updated_label(self.last_updated),
            false,
            None,
        ));
        let _ = menu.append(&MenuItem::with_id(
            "refresh",
            i18n::menu("refresh"),
            true,
            None,
        ));
        let _ = menu.append(&MenuItem::with_id(
            "restart_detector",
            i18n::text("restart_detector"),
            true,
            None,
        ));
        let _ = menu.append(&MenuItem::new(
            &format!(
                "{}: {}",
                i18n::text("about_version"),
                env!("CARGO_PKG_VERSION")
            ),
            false,
            None,
        ));
        let _ = menu.append(&MenuItem::with_id("about", i18n::menu("about"), true, None));
        let _ = menu.append(&MenuItem::with_id("quit", i18n::menu("quit"), true, None));
        MenuView {
            menu,
            signature,
            instances: instance_items,
            table: table_rows,
            usage_period: usage_period_menu,
            usage_period_rows: usage_period_items,
            notifications: notification_item,
            notification_preferences: notification_preference_items,
            test_notification,
            startup: startup_item,
            display: display_items,
            browser_tabs,
            claude_statusline,
            #[cfg(target_os = "linux")]
            xdg_utils,
            icon_states,
        }
    }

    fn update_tray_status(&mut self, force: bool) {
        let Some(tray) = &self.tray else { return };
        let state = summary_state(&self.current);
        let now = Instant::now();
        let state_changed = self.animation.state != state;
        if state_changed {
            self.animation.state = state;
            self.animation.frame = 0;
            self.animation.changed_at = now;
        }
        let frame = animation_frame(state, now.duration_since(self.animation.changed_at));
        let frame_changed = self.animation.frame != frame;
        self.animation.frame = frame;
        let title = summary(&self.current);
        if force || state_changed {
            let _ = tray.set_tooltip(Some(&title));
            tray.set_title(Some(&title));
        }
        if force || state_changed || frame_changed {
            if let Some(icon) = status_icon(state, frame) {
                let _ = tray.set_icon(Some(icon));
            }
        }
    }
}

fn notification_action_label(enabled: bool) -> &'static str {
    if enabled {
        i18n::text("disable_notifications")
    } else {
        i18n::text("enable_notifications")
    }
}

fn startup_action_label(enabled: bool) -> &'static str {
    if enabled {
        i18n::text("disable_startup")
    } else {
        i18n::text("enable_startup")
    }
}

/// The DeepSeek session-jump row: the row's label names what clicking it does.
fn session_jump_label(enabled: bool) -> &'static str {
    if enabled {
        i18n::text("disable_session_jump")
    } else {
        i18n::text("enable_session_jump")
    }
}

fn browser_tab_action_label(enabled: bool) -> &'static str {
    if enabled {
        i18n::text("disable_browser_tabs")
    } else {
        i18n::text("enable_browser_tabs")
    }
}

/// The Claude collector row describes the state the user sees: installing when
/// absent, uninstalling when the collector already owns Claude's statusLine.
fn claude_action_label(installed: bool) -> &'static str {
    if installed {
        i18n::menu("uninstall_claude")
    } else {
        i18n::menu("install_claude")
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, _: &ActiveEventLoop) {
        self.rebuild();
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // The Linux tray reports menu activation through the GTK main loop,
        // which winit does not run; drain it here so a click is handled on the
        // next wake-up instead of never.
        #[cfg(target_os = "linux")]
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
        if self.last_locale_check.elapsed() >= Duration::from_secs(60) {
            self.last_locale_check = Instant::now();
            // The "follow system" row leads with the system language, so keep
            // that detection fresh even when an explicit language is selected.
            if i18n::refresh_system_locale() {
                self.menu = None;
                self.rebuild();
            }
        }
        if self.poll_dialogs() {
            event_loop.exit();
            return;
        }
        let jump = crate::deepseek_jump::Options::from_config(&self.config);
        while let Ok(action) = self.notification_action_rx.try_recv() {
            thread::spawn(move || match action {
                NotificationAction::FocusPid(pid) => {
                    let _ = focus::focus(pid);
                }
                NotificationAction::FocusUrl {
                    url,
                    reuse_tabs,
                    pid,
                } => {
                    open_target(&url, reuse_tabs, jump, pid);
                }
            });
        }
        while let Ok(granted) = self.notification_permission_rx.try_recv() {
            self.config.notifications_enabled = granted;
            self.config.save();
            self.action_busy = false;
            if self.pending_notification_test && granted {
                self.send_test_notification();
            } else if self.pending_notification_test {
                dialog::notice(
                    i18n::text("notification_denied"),
                    i18n::text("notifications_disabled"),
                );
            }
            self.pending_notification_test = false;
            self.rebuild();
        }
        while let Ok(result) = self.action_rx.try_recv() {
            if let ActionResult::BrowserTabs(enabled) = result {
                self.config.browser_tab_reuse = enabled;
                self.config.save();
            }
            #[cfg(target_os = "linux")]
            if let ActionResult::XdgUtils { uninstall, result } = &result {
                match (uninstall, result) {
                    (false, Ok(())) => dialog::notice(
                        i18n::text("xdg_install_done"),
                        i18n::text("install_xdg_utils"),
                    ),
                    (true, Ok(())) => dialog::notice(
                        i18n::text("xdg_uninstall_done"),
                        i18n::text("uninstall_xdg_utils"),
                    ),
                    (_, Err(failure)) => {
                        dialog::notice(&xdg_utils::failure_text(failure), i18n::menu("settings"))
                    }
                }
            }
            if let ActionResult::ClaudeStatusLine { uninstall, result } = result {
                match (uninstall, result) {
                    (true, Ok(())) => dialog::notice(
                        i18n::text("claude_uninstalled"),
                        i18n::menu("install_claude"),
                    ),
                    (false, Ok(())) => dialog::notice(
                        i18n::text("claude_installed"),
                        i18n::menu("uninstall_claude"),
                    ),
                    (true, Err(error)) => {
                        dialog::notice(&error, i18n::text("claude_uninstall_failed"))
                    }
                    (false, Err(error)) => {
                        dialog::notice(&error, i18n::text("claude_install_failed"))
                    }
                }
            }
            self.action_busy = false;
            self.rebuild();
        }
        let mut menu_interacted = false;
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            menu_interacted = true;
            let id = event.id.0.as_str();
            if id == "quit" {
                event_loop.exit();
            } else if id == "about" {
                self.open_about();
            } else if id == "notifications" {
                if self.action_busy {
                    continue;
                }
                self.action_busy = true;
                self.rebuild();
                if self.config.notifications_enabled {
                    self.config.notifications_enabled = false;
                    self.config.save();
                    self.action_busy = false;
                    self.rebuild();
                } else {
                    self.notification_service
                        .request_authorization(self.notification_permission_tx.clone());
                }
            } else if id == "test_notification" {
                self.action_busy = true;
                self.pending_notification_test = true;
                self.rebuild();
                self.notification_service
                    .request_authorization(self.notification_permission_tx.clone());
            } else if let Some(key) = id.strip_prefix("notification_preference:") {
                toggle_notification_preference(&mut self.config, key);
                self.config.save();
                self.menu = None;
                self.rebuild();
            } else if id == "startup" {
                if self.action_busy {
                    continue;
                }
                self.action_busy = true;
                self.rebuild();
                let tx = self.action_tx.clone();
                thread::spawn(move || {
                    startup::toggle();
                    let _ = tx.send(ActionResult::Finished);
                });
            } else if id == "browser_tabs" {
                if self.action_busy {
                    continue;
                }
                self.action_busy = true;
                self.rebuild();
                let current = self.config.browser_tab_reuse;
                let tx = self.action_tx.clone();
                thread::spawn(move || {
                    let enabled = browser_tabs::configure(current);
                    let _ = tx.send(ActionResult::BrowserTabs(enabled));
                });
            } else if id == "claude_statusline" {
                if self.action_busy {
                    continue;
                }
                // Read the state at click time so the dialog matches the row
                // the user just clicked, even if Claude settings changed.
                let uninstall = claude_statusline::is_installed();
                let title = claude_action_label(uninstall);
                let confirm = if uninstall {
                    i18n::text("uninstall")
                } else {
                    i18n::text("install")
                };
                let prompt = if uninstall {
                    i18n::text("claude_uninstall_prompt")
                } else {
                    i18n::text("claude_install_prompt")
                };
                let choice = dialog::choose(
                    prompt,
                    title,
                    &[i18n::text("cancel"), confirm],
                    confirm,
                    Some(i18n::text("cancel")),
                );
                if choice.as_deref() != Some(confirm) {
                    continue;
                }
                self.action_busy = true;
                self.rebuild();
                let tx = self.action_tx.clone();
                thread::spawn(move || {
                    let result = if uninstall {
                        claude_statusline::uninstall()
                    } else {
                        claude_statusline::install()
                    };
                    let _ = tx.send(ActionResult::ClaudeStatusLine { uninstall, result });
                });
            } else if id == "xdg_utils" {
                #[cfg(target_os = "linux")]
                self.toggle_xdg_utils();
            } else if id == "open_login_settings" {
                thread::spawn(startup::open_settings);
            } else if id == "open_notification_settings" {
                thread::spawn(notification_settings::open_settings);
            } else if id == "open_automation_settings" {
                thread::spawn(browser_tabs::open_automation_settings);
            } else if id == "session_jump" {
                self.config.deepseek_session_jump = !self.config.deepseek_session_jump;
                self.config.save();
                self.menu = None;
                self.rebuild();
                // Turning the feature on is the user asking for it, so this is
                // the moment the permission is asked for. Nothing is asked until
                // then — not on launch, and not on a click that only wanted to
                // reach a window.
                #[cfg(target_os = "macos")]
                if self.config.deepseek_session_jump && !crate::deepseek_ax::authorized() {
                    let ask = next_accessibility_ask(
                        &mut self.config.deepseek_accessibility_prompted,
                        false,
                    );
                    self.config.save();
                    thread::spawn(move || run_accessibility_ask(ask));
                }
            } else if id == "open_accessibility_settings" {
                let ask = next_accessibility_ask(
                    &mut self.config.deepseek_accessibility_prompted,
                    crate::deepseek_jump::Capabilities::probe().accessibility,
                );
                self.config.save();
                thread::spawn(move || run_accessibility_ask(ask));
            } else if id == "test_session_jump" {
                if let Some(url) = self.jump_test_target() {
                    let options = crate::deepseek_jump::Options::from_config(&self.config);
                    thread::spawn(move || match crate::deepseek_jump::open(&url, options) {
                        outcome if outcome.route != crate::deepseek_jump::Route::Window => {
                            dialog::notice(
                                i18n::text("session_jump_ok"),
                                i18n::text("test_session_jump"),
                            )
                        }
                        _ => dialog::notice(
                            i18n::text("session_jump_failed"),
                            i18n::text("test_session_jump"),
                        ),
                    });
                }
            } else if id == "refresh" {
                let _ = self.refresh_tx.try_send(WorkerCommand::Refresh);
                self.usage.request_refresh();
            } else if id == "restart_detector" {
                let _ = self.refresh_tx.try_send(WorkerCommand::Restart);
            } else if let Some(key) = id.strip_prefix("usage_period:") {
                // Each row selects the period it names; the background worker
                // rescans at once instead of waiting for its next tick.
                let next = usage::Period::from_key(key);
                if next == self.config.usage_period() {
                    continue;
                }
                self.config.usage_period = next.key().into();
                self.config.save();
                self.usage.set_period(next);
                self.menu = None;
                self.rebuild();
            } else if let Some(key) = id.strip_prefix("display:") {
                toggle_config(&mut self.config, key);
                self.config.save();
                if key == "usage" {
                    self.usage.set_enabled(self.config.show_usage);
                    if self.config.show_usage {
                        self.usage.request_refresh();
                    }
                }
                self.menu = None;
                self.rebuild();
            } else if let Some(key) = id.strip_prefix("conversation_window:") {
                self.config.conversation_window = key.into();
                self.config.save();
                let _ = self.refresh_tx.try_send(WorkerCommand::ConversationWindow(
                    self.config.conversation_window_duration(),
                ));
                self.menu = None;
                self.rebuild();
            } else if let Some(key) = id.strip_prefix("deepseek_window:") {
                self.config.deepseek_desktop_window = key.into();
                self.config.save();
                let _ = self
                    .refresh_tx
                    .try_send(WorkerCommand::DeepSeekDesktopWindow(
                        self.config.deepseek_desktop_window_duration(),
                    ));
                self.menu = None;
                self.rebuild();
            } else if let Some(locale) = id.strip_prefix("locale:") {
                self.config.locale = locale.into();
                self.config.save();
                i18n::set_locale(locale);
                self.menu = None;
                self.rebuild();
            } else if let Some(key) = id.strip_prefix("focus:") {
                // Rows are addressed by key, not pid: one process can host
                // several conversations, each with its own row.
                let target = self
                    .current
                    .iter()
                    .find(|instance| instance.key == key)
                    .map(|instance| (instance.open_url.clone(), instance.pid));
                if let Some((web_url, pid)) = target {
                    let reuse_tabs = self.config.browser_tab_reuse;
                    let jump = crate::deepseek_jump::Options::from_config(&self.config);
                    // The click performs the best jump the ladder can reach. Ask
                    // nothing on the way: a permission prompt fired from a click
                    // that was only trying to reach a window reads as an
                    // obstacle, so the ask lives on the switch itself.
                    thread::spawn(move || match web_url {
                        Some(url) => open_target(&url, reuse_tabs, jump, pid),
                        None => {
                            let _ = focus::focus(pid);
                        }
                    });
                }
            }
        }
        if menu_interacted {
            // On Linux a tray click does not reach us, but selecting an item
            // does: treat that as the demand signal for the next opening.
            self.usage.request_refresh();
        }
        self.update_tray_status(false);
        let interval = if self.about.is_some() || self.update_rx.is_some() {
            80
        } else {
            250
        };
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            std::time::Instant::now() + Duration::from_millis(interval),
        ));
    }
    fn user_event(&mut self, _: &ActiveEventLoop, event: UserEvent) {
        match event {
            // The table's rows already exist; only their text changed.
            UserEvent::Usage => self.rebuild(),
            UserEvent::Scan => self.apply_scan(),
        }
    }
    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

impl App {
    /// Install or remove the Linux runtime dependency.
    ///
    /// It runs the package manager, so it needs root: the row asks first (the
    /// action changes the system outside the app), then hands the work to a
    /// thread so the tray keeps drawing while apt/dnf works.
    #[cfg(target_os = "linux")]
    fn toggle_xdg_utils(&mut self) {
        if self.action_busy {
            return;
        }
        let uninstall = xdg_utils::is_installed();
        let title = xdg_utils::action_label(uninstall);
        let confirm = if uninstall {
            i18n::text("uninstall")
        } else {
            i18n::text("install")
        };
        let prompt = if uninstall {
            i18n::text("xdg_uninstall_prompt")
        } else {
            i18n::text("xdg_install_prompt")
        };
        let choice = dialog::choose(
            prompt,
            title,
            &[i18n::text("cancel"), confirm],
            confirm,
            Some(i18n::text("cancel")),
        );
        if choice.as_deref() != Some(confirm) {
            return;
        }
        self.action_busy = true;
        self.rebuild();
        let tx = self.action_tx.clone();
        thread::spawn(move || {
            let result = if uninstall {
                xdg_utils::uninstall()
            } else {
                xdg_utils::install()
            };
            let _ = tx.send(ActionResult::XdgUtils { uninstall, result });
        });
    }

    /// Take the newest status snapshot, notify on what needs attention, and
    /// redraw the menu.
    fn apply_scan(&mut self) {
        let Some(latest) = self.latest_snapshot.lock().expect("snapshot lock").take() else {
            return;
        };
        for request in self.notifications.update(&latest, &self.config) {
            self.notification_service
                .send(request.with_browser_tab_reuse(self.config.browser_tab_reuse));
        }
        self.current = latest;
        self.last_updated = Some(std::time::SystemTime::now());
        self.rebuild();
        if self.debug_ui {
            write_ui_diagnosis(&self.current);
        }
    }
}

impl App {
    /// Opens the About panel and starts a fresh update check.
    fn open_about(&mut self) {
        // An install is already running; keep its progress window in front.
        if self.update_rx.is_some() {
            return;
        }
        if let Some(panel) = self.about.take() {
            panel.close();
        }
        // Dismiss a leftover "update failed" window from an earlier attempt.
        if let Some(panel) = self.update_panel.take() {
            panel.close();
        }
        self.pending_update = None;
        self.about = about::open();
    }

    /// Advances both dialogs. Returns `true` once an installed update is ready
    /// and the event loop should stop so the process can be replaced.
    fn poll_dialogs(&mut self) -> bool {
        self.poll_about();
        self.poll_update()
    }

    fn poll_about(&mut self) {
        let Some(panel) = self.about.as_mut() else {
            return;
        };
        if let Some(outcome) = panel.poll_check() {
            match outcome {
                update::CheckOutcome::Available(version) => {
                    panel.set_update_available(&version);
                    self.pending_update = Some(version);
                }
                update::CheckOutcome::UpToDate => panel.set_up_to_date(),
                update::CheckOutcome::Failed(_) => panel.set_check_failed(),
            }
        }
        let requested = panel.update_requested();
        let alpha_requested = panel.alpha_requested();
        let visible = panel.is_visible();
        if !visible {
            self.about = None;
        } else if alpha_requested {
            // The link asks for the same install flow, only on the alpha
            // channel; whatever the stable check found no longer applies.
            self.pending_update = None;
            panel.start_alpha_check();
        } else if requested {
            match self.pending_update.take() {
                Some(version) => {
                    panel.close();
                    self.about = None;
                    self.start_update(version);
                }
                // No update known yet: the click was a retry after a failure.
                None => panel.start_check(),
            }
        }
    }

    fn start_update(&mut self, version: String) {
        if let Some(panel) = self.update_panel.take() {
            panel.close();
        }
        self.update_panel = Some(about::UpdatePanel::new(&version));
        self.update_rx = Some(update::spawn_install(version));
    }

    fn poll_update(&mut self) -> bool {
        let Some(receiver) = self.update_rx.clone() else {
            self.dismiss_update_panel();
            return false;
        };
        let mut restart = false;
        loop {
            match receiver.try_recv() {
                Ok(update::Message::Progress(progress)) => {
                    if let Some(panel) = self.update_panel.as_ref() {
                        panel.set_progress(&progress);
                    }
                }
                Ok(update::Message::Finished(result)) => {
                    self.update_rx = None;
                    match result {
                        Ok(executable) => {
                            if let Some(panel) = self.update_panel.as_ref() {
                                panel.set_done();
                            }
                            self.restart_target = Some(executable);
                            restart = true;
                        }
                        Err(error) => {
                            if let Some(panel) = self.update_panel.as_ref() {
                                panel.set_error(&error);
                            }
                        }
                    }
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.update_rx = None;
                    break;
                }
            }
        }
        // A failed install keeps the panel around so the user can read the
        // error; drop it as soon as its Close button dismisses the window.
        self.dismiss_update_panel();
        restart
    }

    fn dismiss_update_panel(&mut self) {
        if self.update_rx.is_none()
            && self
                .update_panel
                .as_ref()
                .is_some_and(|panel| !panel.is_visible())
        {
            self.update_panel = None;
        }
    }

    fn take_restart_target(&mut self) -> Option<PathBuf> {
        self.restart_target.take()
    }

    fn send_test_notification(&mut self) {
        self.notification_service
            .send(notifications::NotificationRequest {
                title: i18n::text("test_notification_title").into(),
                body: i18n::text("test_notification_body").into(),
                action: NotificationAction::FocusPid(0),
            });
    }
}

fn last_updated_label(value: Option<std::time::SystemTime>) -> String {
    let seconds = value
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|value| value.as_secs() % 86_400);
    match seconds {
        Some(value) => format!(
            "{}: {:02}:{:02}",
            i18n::text("last_updated"),
            value / 3600,
            value % 3600 / 60
        ),
        None => format!("{}: --:--", i18n::text("last_updated")),
    }
}

fn write_ui_diagnosis(instances: &[AgentInstance]) {
    let Some(path) = dirs::home_dir().map(|home| home.join(".agent-status-indicator-ui.json"))
    else {
        return;
    };
    let value = serde_json::json!({
        "updated_at": format!("{:?}", std::time::SystemTime::now()),
        "summary": summary(instances),
        "instances": instances,
    });
    let temporary = PathBuf::from(format!("{}.tmp", path.display()));
    let Ok(file) = fs::File::create(&temporary) else {
        return;
    };
    if serde_json::to_writer(file, &value).is_ok() {
        let _ = fs::rename(temporary, path);
    }
}

fn toggle_label(_enabled: bool, label: &str) -> String {
    // Selection state is expressed solely by the row icon (filled vs outline);
    // keep the label itself plain so no checkmark text leaks into any language.
    label.into()
}

/// The Stopped placeholders occupy a tray row only while the matching display
/// setting is on; hiding them leaves just the running sessions in the menu.
fn visible_instances<'a>(
    instances: &'a [AgentInstance],
    config: &Config,
) -> impl Iterator<Item = &'a AgentInstance> {
    let show_stopped = config.show_stopped_agents;
    instances
        .iter()
        .filter(move |instance| instance.state != AgentState::Stopped || show_stopped)
}

fn display_settings() -> [(&'static str, &'static str); 9] {
    [
        ("duration", i18n::text("show_duration")),
        ("model", i18n::text("show_model")),
        ("context_percent", i18n::text("show_context_percent")),
        ("context_used", i18n::text("show_context_used")),
        ("context_total", i18n::text("show_context_total")),
        ("cpu", i18n::text("show_cpu")),
        ("memory", i18n::text("show_memory")),
        ("usage", i18n::text("show_usage")),
        ("stopped_agents", i18n::text("show_stopped_agents")),
    ]
}

fn notification_preferences(config: &Config) -> [(&'static str, &'static str, bool); 5] {
    [
        (
            "waiting_confirmation",
            i18n::text("notify_waiting_confirmation"),
            config.notify_waiting_confirmation,
        ),
        (
            "waiting_reply",
            i18n::text("notify_waiting_reply"),
            config.notify_waiting_reply,
        ),
        (
            "completion",
            i18n::text("notify_completion"),
            config.notify_completion,
        ),
        ("error", i18n::text("notify_error"), config.notify_error),
        (
            "auto_confirm",
            i18n::text("notify_auto_confirm"),
            config.show_waiting_notifications_in_auto_confirm_mode,
        ),
    ]
}

fn toggle_notification_preference(config: &mut Config, key: &str) {
    match key {
        "waiting_confirmation" => {
            config.notify_waiting_confirmation = !config.notify_waiting_confirmation
        }
        "waiting_reply" => config.notify_waiting_reply = !config.notify_waiting_reply,
        "completion" => config.notify_completion = !config.notify_completion,
        "error" => config.notify_error = !config.notify_error,
        "auto_confirm" => {
            config.show_waiting_notifications_in_auto_confirm_mode =
                !config.show_waiting_notifications_in_auto_confirm_mode
        }
        _ => {}
    }
}

pub(crate) fn config_value(config: &Config, key: &str) -> bool {
    match key {
        "duration" => config.show_duration,
        "model" => config.show_model,
        "context_percent" => config.show_context_percent,
        "context_used" => config.show_context_used,
        "context_total" => config.show_context_total,
        "cpu" => config.show_cpu,
        "memory" => config.show_memory,
        "usage" => config.show_usage,
        "stopped_agents" => config.show_stopped_agents,
        _ => false,
    }
}

fn toggle_config(config: &mut Config, key: &str) {
    match key {
        "duration" => config.show_duration = !config.show_duration,
        "model" => config.show_model = !config.show_model,
        "context_percent" => config.show_context_percent = !config.show_context_percent,
        "context_used" => config.show_context_used = !config.show_context_used,
        "context_total" => config.show_context_total = !config.show_context_total,
        "cpu" => config.show_cpu = !config.show_cpu,
        "memory" => config.show_memory = !config.show_memory,
        "usage" => config.show_usage = !config.show_usage,
        "stopped_agents" => config.show_stopped_agents = !config.show_stopped_agents,
        _ => {}
    }
}

fn format_instance(instance: &AgentInstance, config: &Config) -> String {
    let mut text = format!("{}: {}", instance.label, instance.state.label());
    if config.show_duration && instance.uptime.as_secs() >= 60 {
        let minutes = instance.uptime.as_secs() / 60;
        if minutes >= 60 {
            text.push_str(&format!(" ({}h{}m)", minutes / 60, minutes % 60));
        } else {
            text.push_str(&format!(" ({minutes}m)"));
        }
    }
    if config.show_model {
        if let Some(model) = &instance.model {
            text.push_str(&format!(" · {model}"));
        }
    }
    if let Some(ctx) = &instance.context {
        if config.show_context_percent {
            let percent = ctx.used_tokens as f64 * 100.0 / ctx.window_tokens.max(1) as f64;
            text.push_str(&format!(" · {percent:.1}%"));
        }
        match (config.show_context_used, config.show_context_total) {
            (true, true) => text.push_str(&format!(
                " ({}/{})",
                short_tokens(ctx.used_tokens),
                short_tokens(ctx.window_tokens)
            )),
            (true, false) => text.push_str(&format!(
                " · {} {}",
                i18n::text("context_used"),
                short_tokens(ctx.used_tokens)
            )),
            (false, true) => text.push_str(&format!(
                " · {} {}",
                i18n::text("context_total"),
                short_tokens(ctx.window_tokens)
            )),
            _ => {}
        }
    }
    if let Some(usage) = &instance.usage {
        // DeepSeek conversations run through one host process whose figures are
        // host-level, and any other GUI host shared by sibling sessions is the
        // same: leave them to the table and never show them on a session row.
        if !usage.shared && !instance.kind.starts_with("DeepSeek") {
            // Each figure carries its own label. `300M` on its own reads like a
            // token count, and the token rows sit right below in the same menu.
            if config.show_cpu {
                text.push_str(&format!(
                    " · {} {:.1}%",
                    i18n::text("resource_cpu"),
                    usage.cpu
                ));
            }
            if config.show_memory {
                text.push_str(&format!(
                    " · {} {}",
                    i18n::text("resource_memory"),
                    short_bytes(usage.memory_bytes)
                ));
            }
        }
    }
    text
}

/// How a table cell is drawn. A native menu can only weight and colour text, so
/// the table uses those two: placeholders and the header sit back, the total
/// column is bold enough to be read first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CellStyle {
    Value,
    Muted,
    Total,
}

#[derive(Clone, Debug)]
pub(crate) struct Cell {
    pub(crate) text: String,
    pub(crate) style: CellStyle,
    /// These figures are the previous snapshot, kept on screen while a fresh
    /// scan runs. They stay readable but must not look as current as the live
    /// resource rows.
    pub(crate) stale: bool,
}

impl Cell {
    fn new(text: impl Into<String>, style: CellStyle) -> Self {
        Self {
            text: text.into(),
            style,
            stale: false,
        }
    }

    /// A figure, or a muted placeholder when the source has nothing to report.
    fn figure(text: impl Into<String>, style: CellStyle) -> Self {
        let text = text.into();
        let style = if text == TABLE_EMPTY {
            CellStyle::Muted
        } else {
            style
        };
        Self {
            text,
            style,
            stale: false,
        }
    }
}

/// What a cell reads when its source has nothing to report for the window.
pub(crate) const TABLE_EMPTY: &str = "--";

/// The resource and usage table. Every row is one metric: the first column names
/// it, the total follows immediately so the sum is read before the columns, and
/// one column per agent closes the row. Resources and usage share one table so
/// there is one header and one set of tab stops.
pub(crate) fn usage_table(
    instances: &[AgentInstance],
    snapshot: &usage::UsageSnapshot,
    config: &Config,
) -> Vec<Vec<Cell>> {
    usage_table_with_state(instances, snapshot, config, false)
}

/// [`usage_table`] with the on-demand loading state. While a fresh scan runs,
/// the previous token figures are still shown in their old cells, but every
/// token/cost row is marked stale so a reader can tell it apart from the live
/// CPU and memory rows above it. CPU and memory keep their normal style.
pub(crate) fn usage_table_with_state(
    instances: &[AgentInstance],
    snapshot: &usage::UsageSnapshot,
    config: &Config,
    stale: bool,
) -> Vec<Vec<Cell>> {
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    let mut header = vec![
        Cell::new("", CellStyle::Value),
        Cell::new(i18n::text("resource_total"), CellStyle::Total),
    ];
    header.extend(
        model::RESOURCE_AGENTS
            .iter()
            .map(|agent| Cell::new(*agent, CellStyle::Muted)),
    );
    rows.push(header);

    if config.show_cpu || config.show_memory {
        let totals = model::resource_totals(instances);
        let any_used = totals.iter().any(|total| total.used);
        let total_cpu: f32 = totals.iter().map(|total| total.cpu).sum();
        let total_memory = totals
            .iter()
            .fold(0u64, |sum, total| sum.saturating_add(total.memory_bytes));
        let mut cpu = vec![
            Cell::new(i18n::text("resource_cpu"), CellStyle::Value),
            Cell::figure(cpu_text(any_used, total_cpu), CellStyle::Total),
        ];
        let mut memory = vec![
            Cell::new(i18n::text("resource_memory"), CellStyle::Value),
            Cell::figure(memory_text(any_used, total_memory), CellStyle::Total),
        ];
        for total in &totals {
            cpu.push(Cell::figure(
                cpu_text(total.used, total.cpu),
                CellStyle::Value,
            ));
            memory.push(Cell::figure(
                memory_text(total.used, total.memory_bytes),
                CellStyle::Value,
            ));
        }
        if config.show_cpu {
            rows.push(cpu);
        }
        if config.show_memory {
            rows.push(memory);
        }
    }

    if config.show_usage {
        let usage_start = rows.len();
        let total = snapshot.has_data.then_some(&snapshot.total);
        // Cursor records no cache split, so its tokens cannot say anything
        // about the hit share: shown as `--` in its cell and kept out of the
        // total rate instead of diluting it toward zero.
        let cache_known = snapshot
            .agents
            .iter()
            .filter(|agent| cache_split_recorded(agent.kind))
            .filter_map(|agent| agent.counts.as_ref())
            .fold(usage::TokenCounts::default(), |mut sum, counts| {
                sum.add(counts);
                sum
            });
        let cache_total = snapshot
            .has_data
            .then_some(&cache_known)
            .filter(|counts| counts.input > 0);
        let mut input = vec![
            Cell::new(i18n::text("usage_input"), CellStyle::Value),
            Cell::figure(input_text(total), CellStyle::Total),
        ];
        let mut hit = vec![
            Cell::new(i18n::text("usage_hit"), CellStyle::Value),
            Cell::figure(hit_text(cache_total), CellStyle::Total),
        ];
        let mut output = vec![
            Cell::new(i18n::text("usage_output"), CellStyle::Value),
            Cell::figure(output_text(total), CellStyle::Total),
        ];
        let mut cost = vec![
            Cell::new(i18n::text("usage_cost"), CellStyle::Value),
            Cell::figure(cost_text(total), CellStyle::Total),
        ];
        for agent in model::RESOURCE_AGENTS {
            let counts = snapshot
                .agents
                .iter()
                .find(|usage| usage.kind == agent)
                .and_then(|usage| usage.counts.as_ref());
            input.push(Cell::figure(input_text(counts), CellStyle::Value));
            hit.push(Cell::figure(
                hit_text(counts.filter(|_| cache_split_recorded(agent))),
                CellStyle::Value,
            ));
            output.push(Cell::figure(output_text(counts), CellStyle::Value));
            cost.push(Cell::figure(cost_text(counts), CellStyle::Value));
        }
        rows.push(input);
        rows.push(hit);
        rows.push(output);
        rows.push(cost);
        if stale {
            for row in &mut rows[usage_start..] {
                for cell in row {
                    cell.stale = true;
                }
            }
        }
    }

    rows
}

/// One agent's CPU share, or `--` when it has no live process.
fn cpu_text(used: bool, cpu: f32) -> String {
    if used {
        format!("{cpu:.1}%")
    } else {
        TABLE_EMPTY.to_owned()
    }
}

/// One agent's resident memory, or `--` when it has no live process.
fn memory_text(used: bool, memory_bytes: u64) -> String {
    if used {
        short_bytes(memory_bytes)
    } else {
        TABLE_EMPTY.to_owned()
    }
}

fn input_text(counts: Option<&usage::TokenCounts>) -> String {
    counts
        .map(|counts| short_tokens(counts.input))
        .unwrap_or_else(|| TABLE_EMPTY.to_owned())
}

/// The share of the input that came from cache. A percentage, not a pair, so the
/// column carries one number per row.
/// Whether an agent's records carry a cache split. Cursor only stores input and
/// output totals, so a `0%` there would claim "nothing was cached" when the
/// truth is "not measured".
fn cache_split_recorded(agent: &str) -> bool {
    agent != "Cursor"
}

fn hit_text(counts: Option<&usage::TokenCounts>) -> String {
    match counts {
        Some(counts) if counts.input > 0 => {
            format!(
                "{:.0}%",
                counts.input_cached as f64 * 100.0 / counts.input as f64
            )
        }
        _ => TABLE_EMPTY.to_owned(),
    }
}

fn output_text(counts: Option<&usage::TokenCounts>) -> String {
    counts
        .map(|counts| short_tokens(counts.output))
        .unwrap_or_else(|| TABLE_EMPTY.to_owned())
}

fn cost_text(counts: Option<&usage::TokenCounts>) -> String {
    match counts.and_then(|counts| counts.cost) {
        // A mixed total contains an estimate even when part of it came from a
        // record; the approximation sign is what tells the reader so. The
        // currency follows the menu language, so the figure is converted and
        // written the way that language writes money.
        Some(cost) => currency::format(
            cost.usd,
            cost.source != usage::CostSource::Recorded || cost.partial,
        ),
        None => TABLE_EMPTY.to_owned(),
    }
}

/// The line under the cost row: which source the figures came from, and when
/// the public catalog was fetched. Shown even before the catalog is available
/// so the absence of an estimate is explained rather than a surprise.
pub(crate) fn cost_note(snapshot: &usage::UsageSnapshot) -> String {
    let mut note = match &snapshot.pricing {
        Some(info) => {
            i18n::text("usage_cost_note").replace("{date}", &pricing::date_label(info.fetched_at))
        }
        None => i18n::text("usage_cost_note_unavailable").to_owned(),
    };
    // A converted figure is an estimate of a different kind, so the row says
    // which currency it is in and when the rate was published. Before any
    // usage has loaded there is no figure to convert, so this neither reads
    // the saved rate table nor adds a meaningless conversion note.
    if snapshot.has_data {
        if let Some(converted) = currency::rate_note() {
            note.push_str(" · ");
            note.push_str(&converted);
        }
    }
    note
}

/// The footer while a scan is in flight. The loading statement sits with the
/// cost note instead of in the period title, so it stays a quiet status line
/// and does not compete with the period selector.
pub(crate) fn usage_footer(snapshot: &usage::UsageSnapshot, loading: bool) -> String {
    let mut note = cost_note(snapshot);
    if loading {
        note.push_str(" · ");
        note.push_str(i18n::text(if snapshot.has_data {
            "usage_refreshing_stale"
        } else {
            "usage_loading"
        }));
    }
    note
}

/// Plain text rows for the CLI and for platforms whose menus cannot be
/// coloured: the cells keep their order and the styling is dropped. Those
/// menus have no secondary text colour to dim stale figures with, so their
/// token rows carry a quiet trailing ellipsis in the label column instead.
pub(crate) fn table_lines(rows: &[Vec<Cell>]) -> Vec<String> {
    let plain: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            row.iter()
                .enumerate()
                .map(|(index, cell)| {
                    let mut text = cell.text.clone();
                    if !cfg!(target_os = "macos") && index == 0 && cell.stale {
                        text.push_str(" …");
                    }
                    text
                })
                .collect()
        })
        .collect();
    table_text(&plain)
}

/// Text of one period row: a radio-style mark and the period name. The selected
/// row carries a filled circle and the others an empty one.
fn usage_period_row(candidate: usage::Period, selected: bool) -> String {
    let mark = if selected { "●" } else { "○" };
    format!("{mark} {}", candidate.label())
}

/// Open the destination a row carries.
///
/// A DeepSeek Harness address walks the session ladder, which decides for itself
/// whether the conversation, the sidebar or only the window is reachable; every
/// other address is a web page or another application's deep link and keeps its
/// own behaviour.
fn open_target(url: &str, reuse_tabs: bool, options: crate::deepseek_jump::Options, pid: u32) {
    if url.starts_with("dsh://") {
        let outcome = crate::deepseek_jump::open(url, options);
        if !outcome.delivered {
            // No rung could act on this address here, which is the normal state
            // outside macOS: activating the application the row belongs to is
            // what a click did before session routes existed.
            let _ = focus::focus(pid);
        }
        return;
    }
    let _ = web::focus_url(url, reuse_tabs);
}

impl App {
    /// A conversation the self-test can jump to.
    ///
    /// The most interesting row is one the user is already watching — a
    /// conversation mid-turn or waiting for them — and any desktop conversation
    /// will do when none is: the test only needs a session address.
    fn jump_test_target(&self) -> Option<String> {
        use crate::model::AgentState;
        let candidates: Vec<&AgentInstance> = self
            .current
            .iter()
            .filter(|instance| {
                instance
                    .open_url
                    .as_deref()
                    .is_some_and(crate::deepseek_jump::is_session_url)
            })
            .collect();
        candidates
            .iter()
            .find(|instance| {
                matches!(
                    instance.state,
                    AgentState::Working | AgentState::Waiting | AgentState::WaitingReply
                )
            })
            .or_else(|| candidates.first())
            .and_then(|instance| instance.open_url.clone())
    }
}

/// Which half of the accessibility ask a click performs.
///
/// macOS adds an application to the Accessibility list only as a side effect of
/// its own prompt, and that prompt is shown at most once per signature. So the
/// first ask is the prompt alone — the pane is one button away inside it — and
/// every ask after that opens the pane directly. One click, one window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AccessibilityAsk {
    /// The system prompt, which is also what puts the app in the list.
    Prompt,
    /// The Accessibility pane, where the row already exists.
    Pane,
}

/// Pick this click's half of the ask, recording that the prompt has been spent.
///
/// Pure so the rule can be tested without a TCC prompt. A granted app never
/// reaches the prompt again: there is nothing left for it to add.
fn next_accessibility_ask(prompted: &mut bool, authorized: bool) -> AccessibilityAsk {
    if authorized || *prompted {
        AccessibilityAsk::Pane
    } else {
        *prompted = true;
        AccessibilityAsk::Prompt
    }
}

/// Perform the ask chosen by [`next_accessibility_ask`].
///
/// Only ever reached from a click that asks for the grant: turning the
/// session-jump switch on, or pressing the row that names the permission.
/// Launching the app makes no such request.
fn run_accessibility_ask(ask: AccessibilityAsk) -> bool {
    #[cfg(target_os = "macos")]
    {
        return match ask {
            AccessibilityAsk::Prompt => {
                let _ = crate::deepseek_ax::request_authorization();
                true
            }
            AccessibilityAsk::Pane => std::process::Command::new("/usr/bin/open")
                .arg(
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
                )
                .status()
                .is_ok_and(|status| status.success()),
        };
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = ask;
        false
    }
}

/// The top-level submenu title: the current period and, pinned on its right,
/// the concrete local date range. It stays visible while the submenu is closed.
pub(crate) fn usage_period_title_text(period: usage::Period, now: SystemTime) -> String {
    let range = usage_period_range_text(period, now);
    if range.is_empty() {
        format!("{} ▾", period.label())
    } else {
        format!("{}  {range} ▾", period.label())
    }
}

/// Local date of a millisecond timestamp. Uses the offset at that instant, so
/// a range spanning a DST change still names each local calendar day.
fn usage_local_date(ms: i64) -> Option<time::Date> {
    let moment =
        time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()?;
    let offset = time::UtcOffset::local_offset_at(moment).ok()?;
    Some(moment.to_offset(offset).date())
}

/// The concrete local date range of a period, e.g. `2026-12-14 – 2026-12-18`
/// or a single date for the one-day periods.
pub(crate) fn usage_period_range_text(period: usage::Period, now: SystemTime) -> String {
    let (start, end) = usage::window_bounds(period, now);
    let (Some(start), Some(end)) = (usage_local_date(start), usage_local_date(end)) else {
        return String::new();
    };
    if start == end {
        start.to_string()
    } else {
        format!("{start} – {end}")
    }
}

/// The five period rows as the CLI shows them, with a filled circle on the
/// selected one.
fn usage_period_lines(period: usage::Period) -> Vec<String> {
    usage::Period::ALL
        .iter()
        .map(|candidate| usage_period_row(*candidate, *candidate == period))
        .collect()
}

/// Join table cells into menu rows. macOS draws these rows with tab stops (see
/// `macos_menu_symbols::apply_table`), so the cells travel tab-separated: the
/// menu font is proportional and its CJK glyphs are not a whole number of cells
/// wide, so padding a localized label with spaces can never line it up with the
/// numbers after it. Everywhere else the menu is monospaced, so the cells are
/// padded to fixed widths: the label column left-aligned and the rest right.
fn table_text(rows: &[Vec<String>]) -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        rows.iter().map(|row| row.join("\t")).collect()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let columns = rows.first().map(Vec::len).unwrap_or(0);
        let mut widths = vec![0; columns];
        for row in rows {
            for (index, cell) in row.iter().enumerate() {
                widths[index] = widths[index].max(display_width(cell));
            }
        }
        rows.iter()
            .map(|row| {
                let mut line = String::new();
                for (index, cell) in row.iter().enumerate() {
                    if index > 0 {
                        line.push_str("  ");
                    }
                    if index == 0 {
                        line.push_str(&pad_to(cell, widths[index]));
                    } else {
                        line.push_str(&pad_start(cell, widths[index]));
                    }
                }
                line.trim_end().to_owned()
            })
            .collect()
    }
}

/// The mirror of [`pad_to`] used by the numeric columns.
#[cfg(not(target_os = "macos"))]
fn pad_start(value: &str, width: usize) -> String {
    let mut text = " ".repeat(width.saturating_sub(display_width(value)));
    text.push_str(value);
    text
}

/// Pad `value` with spaces to `width` cells. Only the monospaced menus outside
/// macOS need this; the macOS rows carry tab stops instead.
#[cfg(not(target_os = "macos"))]
fn pad_to(value: &str, width: usize) -> String {
    let mut text = value.to_owned();
    text.push_str(&" ".repeat(width.saturating_sub(display_width(value))));
    text
}

/// Display width of `value` in monospace cells: East Asian wide characters take
/// two cells, everything else one. Only the monospaced menus outside macOS need
/// this; the macOS rows carry tab stops instead.
#[cfg(not(target_os = "macos"))]
fn display_width(value: &str) -> usize {
    value
        .chars()
        .map(|character| match character as u32 {
            0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x20000..=0x3FFFD => 2,
            _ => 1,
        })
        .sum()
}

fn short_bytes(value: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let value = value as f64;
    if value >= GIB {
        format!("{:.1}G", value / GIB)
    } else if value >= MIB {
        format!("{:.0}M", value / MIB)
    } else {
        format!("{:.0}K", value / KIB)
    }
}

fn short_tokens(value: u64) -> String {
    if value >= 1_000_000 {
        format!("{:.1}m", value as f64 / 1_000_000.0)
    } else if value >= 1_000 {
        format!("{}k", value / 1_000)
    } else {
        value.to_string()
    }
}

fn summary_state(items: &[AgentInstance]) -> AgentState {
    items
        .iter()
        .filter(|item| !item.informational && item.state != AgentState::Stopped)
        .map(|i| i.state)
        .max()
        .unwrap_or(AgentState::Stopped)
}
fn summary(items: &[AgentInstance]) -> String {
    let active: Vec<_> = items
        .iter()
        .filter(|item| !item.informational && item.state != AgentState::Stopped)
        .collect();
    if active.is_empty() {
        i18n::no_activity().into()
    } else {
        [
            AgentState::Error,
            AgentState::Waiting,
            AgentState::WaitingReply,
            AgentState::Working,
            AgentState::Ready,
        ]
        .into_iter()
        .filter_map(|state| {
            let count = active.iter().filter(|item| item.state == state).count();
            (count > 0).then(|| i18n::state_count(count, state.label()))
        })
        .collect::<Vec<_>>()
        .join(" · ")
    }
}
/// Which beat of the centre-dot breath a live state is on. Every live state
/// breathes on the same two-second beat; the settled states hold still.
fn animation_frame(state: AgentState, elapsed: Duration) -> usize {
    match state {
        AgentState::Waiting | AgentState::WaitingReply | AgentState::Working => {
            (elapsed.as_secs() / 2) as usize % 2
        }
        AgentState::Ready | AgentState::Stopped | AgentState::Error => 0,
    }
}

fn status_icon(state: AgentState, frame: usize) -> Option<Icon> {
    // tray-icon displays a status item at 18pt.  Supplying a high-resolution,
    // antialiased source lets AppKit downsample it cleanly instead of enlarging
    // the original 16px diagnostic raster.
    const STATUS_ICON_PIXELS: usize = 128;
    Icon::from_rgba(
        status_icon_rgba_at_size(state, frame, STATUS_ICON_PIXELS),
        STATUS_ICON_PIXELS as u32,
        STATUS_ICON_PIXELS as u32,
    )
    // A refused bitmap (the platform ran out of icon or GDI handles) skips one
    // refresh; it is not a reason to abort the whole tray.
    .ok()
}

/// The tray's lamp: the same geometry as a menu row, with only the centre dot
/// breathing. The icon never changes size or hue, so the menu bar stays calm
/// while an agent is live.
fn status_icon_rgba_at_size(state: AgentState, frame: usize, size: usize) -> Vec<u8> {
    let dot_radius = match (state, frame) {
        (AgentState::Waiting | AgentState::WaitingReply | AgentState::Working, 0) => {
            LAMP_DOT_RADIUS
        }
        (AgentState::Waiting | AgentState::WaitingReply | AgentState::Working, _) => {
            LAMP_DOT_RADIUS + 0.6
        }
        _ => LAMP_DOT_RADIUS,
    };
    let mut rgba = lamp_rgba_at(state_lamp_color(state), lamp_shape(state), dot_radius, size);
    draw_lamp_marks(state, &mut rgba, size);
    rgba
}

#[cfg(test)]
mod panic_log_tests {
    use super::*;

    #[test]
    fn panic_lines_are_appended_instead_of_truncated() {
        let path = std::env::temp_dir().join(format!(
            "agent-status-indicator-panic-{}/panic.log",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
        append_panic(&path, "first\n");
        append_panic(&path, "second\n");
        assert_eq!(fs::read_to_string(&path).expect("log"), "first\nsecond\n");
        // The path's directory is created on demand, so a first crash on a
        // freshly installed machine still leaves a readable log.
        assert!(path.parent().expect("parent").is_dir());
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }
}

/// Raster menu symbols keep the native menu self-contained on every supported
/// platform.  The reference implementation uses SF Symbols; `muda` does not
/// expose SF Symbols as cross-platform menu images, so these are deliberately
/// small equivalents rather than loading a macOS-only asset at runtime.
#[cfg(not(target_os = "macos"))]
fn toggle_menu_icon(enabled: bool) -> Option<MenuIcon> {
    let mut rgba = empty_menu_icon();
    let color = if enabled {
        [52, 199, 89]
    } else {
        [142, 142, 147]
    };
    let center = MENU_ICON_PIXELS as i32 / 2;
    let outer_radius = 7 * MENU_ICON_SCALE;
    for y in 0..MENU_ICON_PIXELS {
        for x in 0..MENU_ICON_PIXELS {
            let distance = ((x as f32 + 0.5 - center as f32).powi(2)
                + (y as f32 + 0.5 - center as f32).powi(2))
            .sqrt();
            let coverage = if enabled {
                edge_coverage(outer_radius as f32 - distance)
            } else {
                edge_coverage(outer_radius as f32 - distance).min(edge_coverage(
                    distance - (outer_radius - 2 * MENU_ICON_SCALE) as f32,
                ))
            };
            if coverage > 0 {
                blend_pixel(&mut rgba, MENU_ICON_PIXELS, x, y, color, coverage);
            }
        }
    }
    if enabled {
        // `checkmark.circle.fill`, matching the checked SF Symbol used by the
        // SwiftBar menu. It is rendered at 4× and downsampled by AppKit.
        draw_line(
            &mut rgba,
            MENU_ICON_PIXELS,
            MENU_ICON_SCALE as f32,
            (4.0, 8.0),
            (7.0, 11.0),
            1.15,
            [255, 255, 255],
        );
        draw_line(
            &mut rgba,
            MENU_ICON_PIXELS,
            MENU_ICON_SCALE as f32,
            (7.0, 11.0),
            (12.0, 6.0),
            1.15,
            [255, 255, 255],
        );
    }
    MenuIcon::from_rgba(rgba, MENU_ICON_PIXELS as u32, MENU_ICON_PIXELS as u32).ok()
}

/// A compact colored information badge for one-off menu commands (test
/// notification and Claude context collection).  It is intentionally an icon
/// rather than a Unicode glyph so its color and alignment match toggle icons.
#[cfg(not(target_os = "macos"))]
fn menu_symbol_icon(rgb: [u8; 3]) -> Option<MenuIcon> {
    let mut rgba = empty_menu_icon();
    let center = MENU_ICON_PIXELS as i32 / 2;
    let radius = 7 * MENU_ICON_SCALE;
    for y in 0..MENU_ICON_PIXELS {
        for x in 0..MENU_ICON_PIXELS {
            let distance = ((x as f32 + 0.5 - center as f32).powi(2)
                + (y as f32 + 0.5 - center as f32).powi(2))
            .sqrt();
            let coverage = edge_coverage(radius as f32 - distance);
            if coverage > 0 {
                blend_pixel(&mut rgba, MENU_ICON_PIXELS, x, y, rgb, coverage);
            }
        }
    }
    // A white `i` makes the blue test-notification command discoverable while
    // still reading as a neutral app badge for the Claude installer.
    draw_line(
        &mut rgba,
        MENU_ICON_PIXELS,
        MENU_ICON_SCALE as f32,
        (8.5, 6.0),
        (8.5, 11.5),
        0.8,
        [255, 255, 255],
    );
    for y in 3 * MENU_ICON_SCALE..5 * MENU_ICON_SCALE {
        for x in 8 * MENU_ICON_SCALE..10 * MENU_ICON_SCALE {
            set_menu_pixel(&mut rgba, x as usize, y as usize, [255, 255, 255]);
        }
    }
    MenuIcon::from_rgba(rgba, MENU_ICON_PIXELS as u32, MENU_ICON_PIXELS as u32).ok()
}

/// The palette the lamps are drawn from. The values match the tray icon's, so
/// one state reads the same in the menu bar and in the menu.
const LAMP_AMBER: [u8; 3] = [255, 176, 0];
/// Waiting for a reply is the one state that asks the user to act now: keep it
/// noticeably more orange than the amber confirmation, and far from ready green.
const LAMP_ORANGE: [u8; 3] = [255, 122, 0];
const LAMP_BLUE: [u8; 3] = [0, 122, 255];
const LAMP_GREEN: [u8; 3] = [52, 199, 89];
const LAMP_GREY: [u8; 3] = [142, 142, 147];
const LAMP_RED: [u8; 3] = [255, 59, 48];

/// How a lamp is filled. A ring carries the "still going" states, a disc the
/// settled ones; the centre dot of a ring is sized by the caller so the tray can
/// make it breathe.
#[derive(Clone, Copy)]
enum LampShape {
    Ring,
    Disc,
}

/// The resting radius of a ring lamp's centre dot, in the logical 16pt box.
const LAMP_DOT_RADIUS: f32 = 1.6;

/// Which fill a state uses. Both waiting states and the busy state share the
/// ring; the settled states are discs.
fn lamp_shape(state: AgentState) -> LampShape {
    match state {
        AgentState::Waiting | AgentState::WaitingReply | AgentState::Working => LampShape::Ring,
        AgentState::Ready | AgentState::Stopped | AgentState::Error => LampShape::Disc,
    }
}

/// Draw one lamp into a `size`-pixel square, working in the logical 16pt box:
/// the ring runs from r=4 to r=6 and the centre dot from 0 to `dot_radius`. A
/// `dot_radius` of zero draws a hollow ring.
fn lamp_rgba_at(rgb: [u8; 3], shape: LampShape, dot_radius: f32, size: usize) -> Vec<u8> {
    let mut rgba = vec![0; size * size * 4];
    let scale = size as f32 / 16.0;
    let center = size as f32 / 2.0;
    let outer_radius = 6.0 * scale;
    let inner_radius = 4.0 * scale;
    let dot_radius = dot_radius * scale;
    for y in 0..size {
        for x in 0..size {
            let distance =
                ((x as f32 + 0.5 - center).powi(2) + (y as f32 + 0.5 - center).powi(2)).sqrt();
            let coverage = match shape {
                LampShape::Disc => edge_coverage(outer_radius - distance),
                LampShape::Ring => {
                    let ring = edge_coverage(outer_radius - distance)
                        .min(edge_coverage(distance - inner_radius));
                    let centre = edge_coverage(dot_radius - distance);
                    ring.max(centre)
                }
            };
            if coverage > 0 {
                blend_pixel(&mut rgba, size, x, y, rgb, coverage);
            }
        }
    }
    rgba
}

/// Ready carries a check and error an exclamation, drawn in whatever size the
/// lamp was rendered, so the two read apart without relying on colour.
fn draw_lamp_marks(state: AgentState, rgba: &mut [u8], size: usize) {
    let scale = size as f32 / 16.0;
    match state {
        AgentState::Ready => {
            draw_line(
                rgba,
                size,
                scale,
                (5.0, 8.2),
                (7.2, 10.4),
                0.95,
                [255, 255, 255],
            );
            draw_line(
                rgba,
                size,
                scale,
                (7.2, 10.4),
                (11.2, 5.8),
                0.95,
                [255, 255, 255],
            );
        }
        AgentState::Error => {
            draw_line(
                rgba,
                size,
                scale,
                (8.0, 4.6),
                (8.0, 9.6),
                0.9,
                [255, 255, 255],
            );
            draw_dot(rgba, size, scale, (8.0, 11.6), 1.05, [255, 255, 255]);
        }
        _ => {}
    }
}

/// Menu glyph for one session state, drawn with the same lamp geometry the tray
/// icon uses: an amber or blue ring with its centre dot while an agent is busy,
/// a solid disc once it settles. Ready carries a check and error an exclamation
/// so the two read apart without relying on colour. Both waiting states share
/// the same lamp, exactly as the tray icon does.
fn state_menu_icon(state: AgentState) -> Option<MenuIcon> {
    MenuIcon::from_rgba(
        state_menu_rgba(state),
        MENU_ICON_PIXELS as u32,
        MENU_ICON_PIXELS as u32,
    )
    .ok()
}

/// The colour a state's lamp is drawn in. The tray icon, the menu glyph and the
/// row text all come from here, so they never disagree.
pub(crate) fn state_lamp_color(state: AgentState) -> [u8; 3] {
    match state {
        AgentState::Waiting => LAMP_AMBER,
        AgentState::WaitingReply => LAMP_ORANGE,
        AgentState::Working => LAMP_BLUE,
        AgentState::Ready => LAMP_GREEN,
        AgentState::Stopped => LAMP_GREY,
        AgentState::Error => LAMP_RED,
    }
}

/// The colour a row's text takes. On a light menu the pure lamp hues are too
/// faint to read as text, so they are scaled towards black; the icon keeps the
/// full colour either way.
#[cfg(target_os = "macos")]
pub(crate) fn state_text_color(state: AgentState) -> [u8; 3] {
    text_shade(state, macos_menu_symbols::is_dark_appearance())
}

/// The text shade for one state in one menu appearance. Kept separate from
/// [`state_text_color`] so the contrast and hue tests do not depend on the
/// system appearance.
#[cfg(target_os = "macos")]
fn text_shade(state: AgentState, dark: bool) -> [u8; 3] {
    let rgb = state_lamp_color(state);
    if dark {
        lightened(rgb)
    } else if state == AgentState::WaitingReply {
        // The reply warning takes a slightly lighter orange than the generic
        // shade: it is the row the user needs to notice, and this still clears
        // 4.5:1 against the white menu.
        scaled(rgb, 0.7)
    } else {
        darkened(rgb)
    }
}

/// Scale a colour towards black without changing its hue. `0.6` brings every
/// lamp colour to at least 4.5:1 against a white menu.
#[cfg(target_os = "macos")]
fn darkened(rgb: [u8; 3]) -> [u8; 3] {
    scaled(rgb, 0.6)
}

#[cfg(target_os = "macos")]
fn scaled(rgb: [u8; 3], factor: f32) -> [u8; 3] {
    rgb.map(|channel| (channel as f32 * factor).round() as u8)
}

/// Lift a colour towards white by the same idea, for a menu drawn dark where the
/// pure blue and red lamps sit just under 4.5:1.
#[cfg(target_os = "macos")]
fn lightened(rgb: [u8; 3]) -> [u8; 3] {
    rgb.map(|channel| (channel as f32 + (255.0 - channel as f32) * 0.3).round() as u8)
}

/// The lamp behind [`state_menu_icon`], kept separate so the geometry can be
/// asserted without going through the platform icon type.
fn state_menu_rgba(state: AgentState) -> Vec<u8> {
    let mut rgba = lamp_rgba_at(
        state_lamp_color(state),
        lamp_shape(state),
        LAMP_DOT_RADIUS,
        MENU_ICON_PIXELS,
    );
    draw_lamp_marks(state, &mut rgba, MENU_ICON_PIXELS);
    rgba
}

/// A fully transparent image. The table rows carry it so their text starts on
/// the same column as the session rows above them.
fn blank_menu_icon() -> Option<MenuIcon> {
    MenuIcon::from_rgba(
        vec![0; MENU_ICON_PIXELS * MENU_ICON_PIXELS * 4],
        MENU_ICON_PIXELS as u32,
        MENU_ICON_PIXELS as u32,
    )
    .ok()
}

/// Glyph for the empty session list: the hollow ring in the neutral grey. A ring
/// rather than the stopped state's solid disc, so "nothing is running" never
/// reads as a stopped agent, and it keeps the row aligned with the session rows
/// that appear in its place.
fn idle_menu_icon() -> Option<MenuIcon> {
    MenuIcon::from_rgba(
        idle_menu_rgba(),
        MENU_ICON_PIXELS as u32,
        MENU_ICON_PIXELS as u32,
    )
    .ok()
}

fn idle_menu_rgba() -> Vec<u8> {
    lamp_rgba_at(LAMP_GREY, LampShape::Ring, 0.0, MENU_ICON_PIXELS)
}

#[cfg(target_os = "macos")]
fn menu_toggle_icon(_: bool) -> Option<MenuIcon> {
    // macos_menu_symbols attaches the vector image after muda constructs the
    // NSMenu. Avoid allocating an intermediate bitmap on every refresh.
    None
}

#[cfg(not(target_os = "macos"))]
fn menu_toggle_icon(enabled: bool) -> Option<MenuIcon> {
    toggle_menu_icon(enabled)
}

#[cfg(target_os = "macos")]
fn menu_symbol_menu_icon(_: [u8; 3]) -> Option<MenuIcon> {
    None
}

#[cfg(not(target_os = "macos"))]
fn menu_symbol_menu_icon(rgb: [u8; 3]) -> Option<MenuIcon> {
    menu_symbol_icon(rgb)
}

// The native menu renders images at 18pt.  Keep a 128px backing image
// (far beyond a 2× Retina representation) so AppKit can downsample smooth
// curves instead of magnifying a low-resolution bitmap.
const MENU_ICON_PIXELS: usize = 128;
#[cfg(not(target_os = "macos"))]
const MENU_ICON_SCALE: i32 = 8;

#[cfg(not(target_os = "macos"))]
fn empty_menu_icon() -> Vec<u8> {
    vec![0; MENU_ICON_PIXELS * MENU_ICON_PIXELS * 4]
}

#[cfg(not(target_os = "macos"))]
fn set_menu_pixel(rgba: &mut [u8], x: usize, y: usize, rgb: [u8; 3]) {
    blend_pixel(rgba, MENU_ICON_PIXELS, x, y, rgb, 255);
}

/// Source-over blend of one pixel in a `size`-pixel square.
fn blend_pixel(rgba: &mut [u8], size: usize, x: usize, y: usize, rgb: [u8; 3], alpha: u8) {
    if x >= size || y >= size {
        return;
    }
    let pixel = (y * size + x) * 4;
    let source_alpha = alpha as f32 / 255.0;
    let destination_alpha = rgba[pixel + 3] as f32 / 255.0;
    let output_alpha = source_alpha + destination_alpha * (1.0 - source_alpha);
    if output_alpha == 0.0 {
        return;
    }
    for channel in 0..3 {
        let source = rgb[channel] as f32;
        let destination = rgba[pixel + channel] as f32;
        rgba[pixel + channel] = ((source * source_alpha
            + destination * destination_alpha * (1.0 - source_alpha))
            / output_alpha)
            .round() as u8;
    }
    rgba[pixel + 3] = (output_alpha * 255.0).round() as u8;
}

fn edge_coverage(inside_distance: f32) -> u8 {
    ((inside_distance + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A filled circle in the logical 16pt space, used for the dots inside marks.
fn draw_dot(
    rgba: &mut [u8],
    size: usize,
    scale: f32,
    center: (f32, f32),
    radius: f32,
    rgb: [u8; 3],
) {
    let (cx, cy) = (center.0 * scale, center.1 * scale);
    let radius = radius * scale;
    for y in 0..size {
        for x in 0..size {
            let distance = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let coverage = edge_coverage(radius - distance);
            if coverage > 0 {
                blend_pixel(rgba, size, x, y, rgb, coverage);
            }
        }
    }
}

fn draw_line(
    rgba: &mut [u8],
    size: usize,
    scale: f32,
    start: (f32, f32),
    end: (f32, f32),
    radius: f32,
    rgb: [u8; 3],
) {
    let (x1, y1) = (start.0 * scale, start.1 * scale);
    let (x2, y2) = (end.0 * scale, end.1 * scale);
    let dx = x2 - x1;
    let dy = y2 - y1;
    let length_squared = dx * dx + dy * dy;
    let radius = radius * scale;
    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let projection = (((px - x1) * dx + (py - y1) * dy) / length_squared).clamp(0.0, 1.0);
            let nearest_x = x1 + projection * dx;
            let nearest_y = y1 + projection * dy;
            let distance = ((px - nearest_x).powi(2) + (py - nearest_y).powi(2)).sqrt();
            let coverage = edge_coverage(radius - distance);
            if coverage > 0 {
                blend_pixel(rgba, size, x, y, rgb, coverage);
            }
        }
    }
}

#[cfg(test)]
mod animation_tests {
    use super::*;

    #[test]
    fn the_live_states_breathe_on_one_two_second_beat() {
        assert_eq!(
            animation_frame(AgentState::Waiting, Duration::from_millis(1999)),
            0
        );
        assert_eq!(
            animation_frame(AgentState::Waiting, Duration::from_secs(2)),
            1
        );
        assert_eq!(
            animation_frame(AgentState::WaitingReply, Duration::from_secs(2)),
            1
        );
        assert_eq!(
            animation_frame(AgentState::WaitingReply, Duration::from_secs(4)),
            0
        );
    }

    #[test]
    fn working_changes_every_two_seconds() {
        assert_eq!(
            animation_frame(AgentState::Working, Duration::from_millis(1999)),
            0
        );
        assert_eq!(
            animation_frame(AgentState::Working, Duration::from_secs(2)),
            1
        );
        assert_eq!(
            animation_frame(AgentState::Working, Duration::from_secs(4)),
            0
        );
    }

    #[test]
    fn ready_and_stopped_are_static() {
        assert_eq!(
            animation_frame(AgentState::Ready, Duration::from_secs(99)),
            0
        );
        assert_eq!(
            animation_frame(AgentState::Stopped, Duration::from_secs(99)),
            0
        );
    }

    #[test]
    fn status_icon_has_ring_and_center_dot() {
        // Production size: the ring runs from r=32 to r=48 around the centre and
        // the resting dot reaches r=12.8.
        let rgba = status_icon_rgba_at_size(AgentState::Working, 0, 128);
        let alpha = |x: usize, y: usize| rgba[(y * 128 + x) * 4 + 3];
        assert_eq!(alpha(64, 64), 255);
        // Between the dot and the ring there is a gap.
        assert_eq!(alpha(64, 84), 0);
        // The ring itself.
        assert_eq!(alpha(64, 104), 255);
        // And nothing outside it.
        assert_eq!(alpha(64, 120), 0);
    }

    #[test]
    fn ready_icon_is_a_solid_green_circle_with_a_check() {
        let rgba = status_icon_rgba_at_size(AgentState::Ready, 0, 128);
        let pixel = |x: usize, y: usize| &rgba[(y * 128 + x) * 4..(y * 128 + x + 1) * 4];
        // The disc is green away from the white check.
        assert_eq!(pixel(64, 96), &[52, 199, 89, 255]);
        // The check crosses the middle, and nothing spills outside the disc.
        assert_eq!(pixel(64, 64), &[255, 255, 255, 255]);
        assert_eq!(pixel(64, 120)[3], 0);
    }

    #[test]
    fn the_tray_breathes_without_changing_shape_or_hue() {
        // Only the centre dot moves between the two beats: comparing everything
        // outside the dot's reach keeps the ring and the disc identical.
        let calm = status_icon_rgba_at_size(AgentState::Waiting, 0, 128);
        let beat = status_icon_rgba_at_size(AgentState::Waiting, 1, 128);
        let mut differing = 0;
        for index in (0..calm.len()).step_by(4) {
            if calm[index..index + 4] != beat[index..index + 4] {
                differing += 1;
            }
        }
        assert!(differing > 0, "the dot has to breathe");
        // The ring sits at r=4..6 in the 16pt box, so beyond r=3 nothing may
        // change between the beats.
        let middle = 64.0_f32;
        for y in 0..128_usize {
            for x in 0..128_usize {
                let dx = x as f32 + 0.5 - middle;
                let dy = y as f32 + 0.5 - middle;
                if (dx * dx + dy * dy).sqrt() / 8.0 > 3.0 {
                    let pixel = (y as usize * 128 + x as usize) * 4;
                    assert_eq!(
                        calm[pixel..pixel + 4],
                        beat[pixel..pixel + 4],
                        "pixel ({x}, {y}) changed outside the dot"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod menu_icon_tests {
    use super::*;

    fn bitmap(state: AgentState) -> Vec<u8> {
        state_menu_rgba(state)
    }

    fn pixel(rgba: &[u8], x: usize, y: usize) -> &[u8] {
        &rgba[(y * MENU_ICON_PIXELS + x) * 4..][..4]
    }

    fn alpha(rgba: &[u8], x: usize, y: usize) -> u8 {
        rgba[(y * MENU_ICON_PIXELS + x) * 4 + 3]
    }

    fn center(state: AgentState) -> [u8; 4] {
        let rgba = bitmap(state);
        let middle = MENU_ICON_PIXELS / 2;
        pixel(&rgba, middle, middle)
            .try_into()
            .expect("four channels")
    }

    #[test]
    fn every_state_draws_a_distinct_lamp() {
        // The confirmation wait is amber and the reply wait is orange: they
        // share the ring geometry but must not share a bitmap.
        assert_ne!(
            bitmap(AgentState::Waiting),
            bitmap(AgentState::WaitingReply)
        );
        let states = [
            AgentState::Waiting,
            AgentState::WaitingReply,
            AgentState::Working,
            AgentState::Ready,
            AgentState::Stopped,
            AgentState::Error,
        ];
        let bitmaps: Vec<Vec<u8>> = states.iter().map(|state| bitmap(*state)).collect();
        for (index, rgba) in bitmaps.iter().enumerate() {
            assert!(
                rgba.iter().skip(3).step_by(4).any(|alpha| *alpha > 0),
                "{:?} paints nothing",
                states[index]
            );
            for other in bitmaps.iter().skip(index + 1) {
                assert_ne!(rgba, other, "{:?} shares its bitmap", states[index]);
            }
        }
    }

    #[test]
    fn the_lamp_mirrors_the_tray_geometry() {
        // Both waiting states carry the ring and its centre dot, and the busy
        // state is the same shape in blue. The reply wait is the sharper orange.
        assert_eq!(
            center(AgentState::Waiting),
            [LAMP_AMBER[0], LAMP_AMBER[1], LAMP_AMBER[2], 255]
        );
        assert_eq!(
            center(AgentState::WaitingReply),
            [LAMP_ORANGE[0], LAMP_ORANGE[1], LAMP_ORANGE[2], 255]
        );
        assert_eq!(
            center(AgentState::Working),
            [LAMP_BLUE[0], LAMP_BLUE[1], LAMP_BLUE[2], 255]
        );
        // The settled states are solid discs.
        assert_eq!(
            center(AgentState::Stopped),
            [LAMP_GREY[0], LAMP_GREY[1], LAMP_GREY[2], 255]
        );
        // The ring is a ring: the gap between it and the dot stays empty.
        let waiting = bitmap(AgentState::Waiting);
        let middle = MENU_ICON_PIXELS / 2;
        assert_eq!(alpha(&waiting, middle, middle + 25), 0);
        assert_eq!(alpha(&waiting, middle, middle + 40), 255);
    }

    #[test]
    fn the_icon_ring_uses_the_lamp_colour() {
        // The glyph is painted from `state_lamp_color`, the single palette the
        // row text also derives from.
        for state in [
            AgentState::Waiting,
            AgentState::WaitingReply,
            AgentState::Working,
            AgentState::Ready,
            AgentState::Stopped,
            AgentState::Error,
        ] {
            let rgba = bitmap(state);
            let middle = MENU_ICON_PIXELS / 2;
            let ring = pixel(&rgba, middle, middle + 40);
            assert_eq!(ring[..3], state_lamp_color(state), "{state:?}");
        }
    }

    #[test]
    fn the_empty_list_is_a_hollow_grey_ring() {
        // Aligned with the session rows it replaces, but hollow, so "nothing is
        // running" cannot be read as a stopped agent's solid disc.
        let idle = idle_menu_rgba();
        let middle = MENU_ICON_PIXELS / 2;
        assert_eq!(alpha(&idle, middle, middle), 0);
        assert_eq!(
            pixel(&idle, middle, middle + 40),
            &[LAMP_GREY[0], LAMP_GREY[1], LAMP_GREY[2], 255]
        );
        assert_ne!(idle, bitmap(AgentState::Stopped));
        assert_ne!(idle, bitmap(AgentState::WaitingReply));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_text_shade_stays_readable_on_a_dark_menu() {
        // A dark menu takes the lamp colour lifted towards white; the icon keeps
        // the lamp colour itself.
        fn luminance(rgb: [u8; 3]) -> f64 {
            let channel = |value: u8| {
                let value = value as f64 / 255.0;
                if value <= 0.03928 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])
        }
        // The system dark menu surface.
        let menu = [30, 30, 30];
        let menu_luminance = luminance(menu);
        for state in [
            AgentState::Waiting,
            AgentState::WaitingReply,
            AgentState::Working,
            AgentState::Ready,
            AgentState::Stopped,
            AgentState::Error,
        ] {
            let lamp = state_lamp_color(state);
            let text = text_shade(state, true);
            assert_ne!(text, lamp, "{state:?} text must lift off the lamp");
            let contrast = (luminance(text) + 0.05) / (menu_luminance + 0.05);
            assert!(
                contrast >= 4.5,
                "{state:?} text reaches only {contrast:.2}:1"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_text_shade_stays_readable_on_a_light_menu() {
        // The icon keeps the lamp colour; the text only takes a darkened shade,
        // and that shade has to clear WCAG AA against a white menu.
        fn luminance(rgb: [u8; 3]) -> f64 {
            let channel = |value: u8| {
                let value = value as f64 / 255.0;
                if value <= 0.03928 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])
        }
        for state in [
            AgentState::Waiting,
            AgentState::WaitingReply,
            AgentState::Working,
            AgentState::Ready,
            AgentState::Stopped,
            AgentState::Error,
        ] {
            let lamp = state_lamp_color(state);
            let text = text_shade(state, false);
            assert_ne!(text, lamp, "{state:?} text must be darker than the lamp");
            let contrast = (1.05) / (luminance(text) + 0.05);
            assert!(
                contrast >= 4.5,
                "{state:?} text reaches only {contrast:.2}:1"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn waiting_reply_stands_apart_from_ready_and_confirmation() {
        assert_ne!(
            state_lamp_color(AgentState::WaitingReply),
            state_lamp_color(AgentState::Waiting)
        );
        assert_ne!(
            state_lamp_color(AgentState::WaitingReply),
            state_lamp_color(AgentState::Ready)
        );
        for dark in [false, true] {
            let reply = text_shade(AgentState::WaitingReply, dark);
            let ready = text_shade(AgentState::Ready, dark);
            assert_ne!(reply, ready);
            // Orange has more red and less green than the ready text in both
            // appearances, so the two do not read as shades of the same colour.
            assert!(reply[0] > ready[0], "reply lacks red separation: {reply:?}");
            assert!(reply[1] < ready[1], "reply is too green: {reply:?}");
        }
    }

    #[test]
    fn the_tray_and_the_menu_share_one_lamp() {
        // Same geometry, same palette, same marks: only the tray's breathing dot
        // may ever differ, and that is beat 1.
        for state in [
            AgentState::Waiting,
            AgentState::WaitingReply,
            AgentState::Working,
            AgentState::Ready,
            AgentState::Stopped,
            AgentState::Error,
        ] {
            assert_eq!(
                status_icon_rgba_at_size(state, 0, MENU_ICON_PIXELS),
                state_menu_rgba(state),
                "{state:?} draws differently in the tray and the menu"
            );
        }
    }

    #[test]
    fn ready_and_error_carry_a_white_mark() {
        // The exclamation runs down the middle, the check crosses the lower
        // left, and a state without a mark keeps its own colour there.
        let error = bitmap(AgentState::Error);
        let stopped = bitmap(AgentState::Stopped);
        let ready = bitmap(AgentState::Ready);
        assert_eq!(pixel(&error, 64, 55), &[255, 255, 255, 255]);
        assert_eq!(pixel(&stopped, 64, 55), &[142, 142, 147, 255]);
        let check = pixel(&ready, 58, 83);
        assert!(
            check[..3].iter().all(|channel| *channel > 200),
            "ready needs its check, got {check:?}"
        );
        assert_eq!(pixel(&stopped, 58, 83), &[142, 142, 147, 255]);
    }
}

#[cfg(test)]
mod summary_tests {
    use super::*;

    fn instance(state: AgentState) -> AgentInstance {
        AgentInstance {
            key: "1".into(),
            kind: "Test".into(),
            label: "Test".into(),
            pid: 1,
            cwd: None,
            state,
            uptime: Duration::ZERO,
            model: None,
            context: None,
            open_url: None,
            automatic_confirmation_mode: false,
            informational: false,
            state_from_session: true,
            usage: None,
        }
    }

    #[test]
    fn stopped_items_are_excluded_from_summary() {
        assert_eq!(summary(&[instance(AgentState::Stopped)]), "无活动");
        assert_eq!(
            summary_state(&[instance(AgentState::Stopped)]),
            AgentState::Stopped
        );
    }

    #[test]
    fn informational_rows_stay_out_of_the_summary() {
        let mut instance = AgentInstance {
            key: "desktop:host:alert".into(),
            kind: "DeepSeek Harness".into(),
            label: i18n::profile_missing().to_owned(),
            pid: 43958,
            cwd: None,
            state: AgentState::Ready,
            uptime: Duration::ZERO,
            model: None,
            context: None,
            open_url: None,
            automatic_confirmation_mode: false,
            informational: true,
            state_from_session: true,
            usage: None,
        };
        assert_eq!(summary_state(&[instance.clone()]), AgentState::Stopped);
        assert_eq!(summary(&[instance.clone()]), i18n::no_activity());
        // A real row beside it still drives the summary.
        instance.informational = false;
        instance.state = AgentState::Working;
        assert_eq!(summary_state(&[instance]), AgentState::Working);
    }

    #[test]
    fn informational_rows_are_never_notified() {
        let config = Config::default();
        let mut instance = AgentInstance {
            key: "desktop:host:alert".into(),
            kind: "DeepSeek Harness".into(),
            label: i18n::profile_missing().to_owned(),
            pid: 43958,
            cwd: None,
            state: AgentState::Waiting,
            uptime: Duration::ZERO,
            model: None,
            context: None,
            open_url: None,
            automatic_confirmation_mode: false,
            informational: true,
            state_from_session: true,
            usage: None,
        };
        assert!(!notifications::should_notify(&instance, &config));
        instance.informational = false;
        assert!(notifications::should_notify(&instance, &config));
    }

    #[test]
    fn summary_includes_each_live_state_in_priority_order() {
        assert_eq!(
            summary(&[
                instance(AgentState::Ready),
                instance(AgentState::WaitingReply),
                instance(AgentState::Working),
                instance(AgentState::Stopped),
            ]),
            "1个等待回复 · 1个进行中 · 1个就绪"
        );
    }
}

#[cfg(test)]
mod stopped_visibility_tests {
    use super::*;

    fn instance(state: AgentState) -> AgentInstance {
        AgentInstance {
            key: "1".into(),
            kind: "Test".into(),
            label: "Test".into(),
            pid: 1,
            cwd: None,
            state,
            uptime: Duration::ZERO,
            model: None,
            context: None,
            open_url: None,
            automatic_confirmation_mode: false,
            informational: false,
            state_from_session: true,
            usage: None,
        }
    }

    fn config(show_stopped: bool) -> Config {
        let mut config = Config::default();
        config.show_stopped_agents = show_stopped;
        config
    }

    #[test]
    fn stopped_rows_are_visible_by_default() {
        let instances = [instance(AgentState::Stopped), instance(AgentState::Working)];
        let visible: Vec<_> = visible_instances(&instances, &config(true)).collect();
        assert_eq!(visible.len(), 2);
    }

    #[test]
    fn stopped_rows_can_be_hidden() {
        let instances = [instance(AgentState::Stopped), instance(AgentState::Working)];
        let visible: Vec<_> = visible_instances(&instances, &config(false)).collect();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].state, AgentState::Working);
    }

    #[test]
    fn display_settings_include_stopped_agents_toggle() {
        let keys = display_settings();
        assert_eq!(keys.len(), 9);
        assert!(keys.iter().any(|(key, _)| *key == "usage"));
        assert!(keys.iter().any(|(key, _)| *key == "stopped_agents"));
        assert!(keys.iter().any(|(key, _)| *key == "cpu"));
        assert!(keys.iter().any(|(key, _)| *key == "memory"));
        let hidden = Config {
            show_stopped_agents: false,
            ..Config::default()
        };
        assert!(!config_value(&hidden, "stopped_agents"));
    }

    #[test]
    fn icon_states_list_one_entry_per_setting_row_in_menu_order() {
        // `apply_toggle_icons` walks the rows and this vector in lockstep, so a
        // row inserted anywhere must move its state with it.
        let config = Config::default();
        let preferences = notification_preferences(&config);
        let display = display_settings();
        let states = icon_row_states(&config, true, false);
        assert_eq!(states.len(), 1 + preferences.len() + 3 + display.len());
        assert_eq!(states[0], config.notifications_enabled);
        assert_eq!(
            &states[1..1 + preferences.len()],
            &preferences.map(|(_, _, enabled)| enabled)[..]
        );
        let after_preferences = 1 + preferences.len();
        assert_eq!(states[after_preferences], config.browser_tab_reuse);
        assert!(states[after_preferences + 1], "startup state is passed in");
        assert!(!states[after_preferences + 2], "Claude state is passed in");
        assert_eq!(
            &states[after_preferences + 3..],
            &display.map(|(key, _)| config_value(&config, key))[..]
        );
    }
}

#[cfg(test)]
mod accessibility_ask_tests {
    use super::*;

    #[test]
    fn the_first_ask_is_the_prompt_and_later_ones_are_the_pane() {
        // The prompt is the only thing that puts the app in the Accessibility
        // list, and macOS shows it once per signature: spending it on the first
        // click is what lets every later click be a single window.
        let mut prompted = false;
        assert_eq!(
            next_accessibility_ask(&mut prompted, false),
            AccessibilityAsk::Prompt
        );
        assert!(prompted, "the prompt counts as spent once chosen");
        assert_eq!(
            next_accessibility_ask(&mut prompted, false),
            AccessibilityAsk::Pane
        );
    }

    #[test]
    fn a_granted_app_goes_straight_to_the_pane() {
        // With the grant in place there is nothing for the prompt to add, and the
        // row stays useful as the way back to that pane.
        let mut prompted = false;
        assert_eq!(
            next_accessibility_ask(&mut prompted, true),
            AccessibilityAsk::Pane
        );
        assert!(
            !prompted,
            "a granted app must not record a prompt it never needed"
        );
    }

    #[test]
    fn a_remembered_prompt_survives_a_restart() {
        // The prompt is once per signature, so the flag has to outlive the run
        // that spent it: otherwise every launch would ask again to no effect.
        let mut config = Config::default();
        assert!(!config.deepseek_accessibility_prompted);
        config.deepseek_accessibility_prompted = true;
        let json = serde_json::to_string(&config).expect("serialise");
        assert!(
            json.contains(r#""deepseek_accessibility_prompted":true"#),
            "{json}"
        );
        let back: Config = serde_json::from_str(&json).expect("deserialise");
        assert!(back.deepseek_accessibility_prompted);
    }
}

#[cfg(test)]
mod usage_table_tests {
    use super::*;
    use crate::usage::{TokenCounts, UsageSnapshot};

    fn counts(input: u64, cached: u64, output: u64, cost: Option<f64>) -> TokenCounts {
        TokenCounts {
            input,
            input_cached: cached,
            input_cache_write: 0,
            output,
            cost: cost.map(usage::Cost::recorded),
        }
    }

    fn snapshot(agents: Vec<Option<TokenCounts>>) -> UsageSnapshot {
        let mut snapshot = UsageSnapshot::empty(usage::Period::Day);
        for (agent, counts) in snapshot.agents.iter_mut().zip(agents) {
            agent.counts = counts;
        }
        snapshot.has_data = snapshot.agents.iter().any(|agent| agent.counts.is_some());
        if snapshot.has_data {
            let mut total = TokenCounts::default();
            for agent in &snapshot.agents {
                if let Some(counts) = &agent.counts {
                    total.add(counts);
                }
            }
            snapshot.total = total;
        }
        snapshot
    }

    fn fill() -> UsageSnapshot {
        snapshot(vec![
            Some(counts(22_600_000, 21_800_000, 313_000, None)),
            Some(counts(1_200_000, 900_000, 40_000, None)),
            None,
            None,
            Some(counts(8_900_000, 8_845_696, 66_652, Some(0.148))),
        ])
    }

    /// Every row on, which the table tests need regardless of the shipped
    /// default (a fresh install shows only the usage rows).
    fn table_config(show_cpu: bool, show_memory: bool, show_usage: bool) -> Config {
        Config {
            show_cpu,
            show_memory,
            show_usage,
            ..Config::default()
        }
    }

    fn table() -> Vec<Vec<Cell>> {
        usage_table(&[], &fill(), &table_config(true, true, true))
    }

    fn cell(rows: &[Vec<Cell>], row: usize, column: usize) -> (String, CellStyle) {
        (rows[row][column].text.clone(), rows[row][column].style)
    }

    #[test]
    fn the_table_names_the_rows_then_the_total_then_the_agents() {
        let rows = table();
        // Header plus six metrics: CPU, memory, input, hit, output, cost.
        assert_eq!(rows.len(), 7);
        assert_eq!(cell(&rows, 0, 0).0, "");
        assert_eq!(
            cell(&rows, 0, 1),
            (i18n::text("resource_total").to_owned(), CellStyle::Total)
        );
        for (index, agent) in crate::model::RESOURCE_AGENTS.iter().enumerate() {
            assert_eq!(
                cell(&rows, 0, index + 2),
                ((*agent).to_owned(), CellStyle::Muted)
            );
        }
        let metrics = [
            i18n::text("resource_cpu"),
            i18n::text("resource_memory"),
            i18n::text("usage_input"),
            i18n::text("usage_hit"),
            i18n::text("usage_output"),
            i18n::text("usage_cost"),
        ];
        for (index, label) in metrics.iter().enumerate() {
            assert_eq!(
                cell(&rows, index + 1, 0),
                ((*label).to_owned(), CellStyle::Value)
            );
        }
    }

    #[test]
    fn every_row_carries_the_same_columns() {
        let lines = table_lines(&table());
        // macOS rows carry tab-separated cells and get their tab stops at draw
        // time, so every row must have one cell per column.
        #[cfg(target_os = "macos")]
        {
            let columns = crate::model::RESOURCE_AGENTS.len() + 2;
            for line in &lines {
                assert_eq!(line.split('\t').count(), columns, "{line}");
            }
        }
        // Elsewhere the rows are space-padded for a monospaced menu, so they have
        // to end on the same cell as well.
        #[cfg(not(target_os = "macos"))]
        {
            let widest = lines.iter().map(|line| display_width(line)).max().unwrap();
            for line in &lines {
                assert_eq!(display_width(line), widest, "{line}");
            }
        }
    }

    #[test]
    fn the_hit_column_reads_as_a_percentage_of_the_input() {
        let rows = table();
        // Claude served 21.8m of 22.6m from cache, Codex 900k of 1.2m and Pi
        // 8.845696m of 8.9m; the agents with no records stay empty.
        assert_eq!(cell(&rows, 4, 2).0, "96%");
        assert_eq!(cell(&rows, 4, 3).0, "75%");
        assert_eq!(cell(&rows, 4, 6).0, "99%");
        assert_eq!(
            cell(&rows, 4, 4),
            (TABLE_EMPTY.to_owned(), CellStyle::Muted)
        );
    }

    #[test]
    fn an_agent_without_a_cache_split_reads_empty_in_the_hit_row() {
        let snap = snapshot(vec![
            Some(counts(1_000_000, 900_000, 10_000, None)),
            None,
            None,
            None,
            None,
            None,
            None,
            Some(counts(1_000_000, 0, 10_000, None)),
        ]);
        let rows = usage_table(&[], &snap, &table_config(true, true, true));
        // Cursor records only input and output, so its hit cell is `--`, never
        // a `0%` that would read as "nothing was cached".
        assert_eq!(cell(&rows, 4, 9).0, TABLE_EMPTY);
        // Its cache-less input still counts as input, but stays out of the
        // total hit rate instead of diluting Claude's 90%.
        assert_eq!(cell(&rows, 3, 9).0, "1.0m");
        assert_eq!(cell(&rows, 4, 1).0, "90%");
    }

    #[test]
    fn output_and_cost_keep_their_own_rows() {
        let rows = table();
        // Output has no cache to hit, so it is a count on its own row.
        assert_eq!(cell(&rows, 5, 2).0, "313k");
        assert_eq!(cell(&rows, 5, 3).0, "40k");
        // Only Pi recorded a cost; the others read as no data. The suite runs
        // in the default language with no rate table (`currency::rates()` is
        // empty under test), so the cell is the USD fallback written for
        // Chinese: `US$`, because `$` alone would sit next to a converted
        // figure at runtime. `currency`'s own tests cover the converted forms.
        assert_eq!(cell(&rows, 6, 6).0, "US$0.15");
        assert_eq!(
            cell(&rows, 6, 2),
            (TABLE_EMPTY.to_owned(), CellStyle::Muted)
        );
    }

    #[test]
    fn estimated_costs_are_marked_so_the_source_is_visible() {
        let mut estimated = counts(1_000_000, 0, 10_000, None);
        estimated.cost = Some(usage::Cost::estimated(0.148, false));
        let snap = snapshot(vec![Some(estimated)]);
        let rows = usage_table(&[], &snap, &table_config(true, true, true));
        assert_eq!(cell(&rows, 6, 2).0, "≈US$0.15");
        assert_eq!(cell(&rows, 6, 1).0, "≈US$0.15");

        // Adding a recorded agent to an estimate makes the total mixed; it
        // still carries the approximation sign.
        let mixed = snapshot(vec![
            Some(counts(1_000_000, 0, 10_000, Some(1.0))),
            Some(estimated),
        ]);
        let rows = usage_table(&[], &mixed, &table_config(true, true, true));
        assert_eq!(cell(&rows, 6, 2).0, "US$1.00");
        assert_eq!(cell(&rows, 6, 3).0, "≈US$0.15");
        assert_eq!(cell(&rows, 6, 1).0, "≈US$1.15");

        // A recorded amount that could not cover every model is a lower bound,
        // so it must not look exact either.
        let mut partial = counts(1_000_000, 0, 10_000, Some(1.0));
        partial.cost.as_mut().expect("cost").partial = true;
        let snap = snapshot(vec![Some(partial)]);
        let rows = usage_table(&[], &snap, &table_config(true, true, true));
        assert_eq!(cell(&rows, 6, 2).0, "≈US$1.00");
    }

    #[test]
    fn the_cost_note_names_the_public_price_source_and_its_date() {
        let mut snapshot = fill();
        assert_eq!(
            cost_note(&snapshot),
            i18n::text("usage_cost_note_unavailable")
        );
        snapshot.pricing = Some(pricing::PriceInfo {
            source: "models.dev",
            fetched_at: 1_791_000_000,
        });
        assert_eq!(
            cost_note(&snapshot),
            i18n::text("usage_cost_note").replace("{date}", "2026-10-03")
        );
        assert!(cost_note(&snapshot).contains("models.dev"));
    }

    #[test]
    fn the_total_column_sits_next_to_the_row_name_and_sums_what_reported() {
        let rows = table();
        assert_eq!(cell(&rows, 3, 1), ("32.7m".to_owned(), CellStyle::Total));
        assert_eq!(cell(&rows, 5, 1), ("419k".to_owned(), CellStyle::Total));
        assert_eq!(cell(&rows, 6, 1), ("US$0.15".to_owned(), CellStyle::Total));
    }

    #[test]
    fn an_empty_table_reports_no_data_in_every_cell() {
        let rows = usage_table(
            &[],
            &snapshot(vec![None; 5]),
            &table_config(true, true, true),
        );
        assert_eq!(rows.len(), 7);
        for row in rows.iter().skip(1) {
            for value in row.iter().skip(1) {
                assert_eq!(value.text, TABLE_EMPTY);
                assert_eq!(value.style, CellStyle::Muted);
            }
        }
    }

    #[test]
    fn the_display_options_choose_which_rows_exist() {
        let resources = usage_table(&[], &fill(), &table_config(true, true, false));
        assert_eq!(resources.len(), 3, "header, CPU and memory");
        let usage = usage_table(&[], &fill(), &table_config(false, false, true));
        assert_eq!(usage.len(), 5, "header, input, hit, output and cost");
        assert_eq!(usage[1][0].text, i18n::text("usage_input"));
        // CPU and memory are switched separately, so either can stand alone.
        let cpu_only = usage_table(&[], &fill(), &table_config(true, false, false));
        assert_eq!(cpu_only.len(), 2, "header and CPU");
        assert_eq!(cpu_only[1][0].text, i18n::text("resource_cpu"));
        let memory_only = usage_table(&[], &fill(), &table_config(false, true, false));
        assert_eq!(memory_only.len(), 2, "header and memory");
        assert_eq!(memory_only[1][0].text, i18n::text("resource_memory"));
        // Both off leaves no table at all, only the header.
        let none = usage_table(&[], &fill(), &table_config(false, false, false));
        assert_eq!(none.len(), 1);
    }

    #[test]
    fn stale_token_rows_keep_their_values_but_gain_a_quiet_stale_marker() {
        let config = table_config(true, true, true);
        let fresh = usage_table(&[], &fill(), &config);
        let stale = usage_table_with_state(&[], &fill(), &config, true);
        assert_eq!(fresh.len(), stale.len());
        for (fresh_row, stale_row) in fresh.iter().zip(&stale) {
            assert_eq!(fresh_row.len(), stale_row.len());
            for (fresh_cell, stale_cell) in fresh_row.iter().zip(stale_row) {
                assert_eq!(fresh_cell.text, stale_cell.text);
                assert_eq!(fresh_cell.style, stale_cell.style);
                assert!(!fresh_cell.stale);
            }
        }
        // Only the token block is marked: CPU and memory are live values.
        for row in &stale[..3] {
            assert!(row.iter().all(|cell| !cell.stale));
        }
        assert_eq!(
            stale.len(),
            7,
            "header, CPU, memory, input, hit, output, cost"
        );
        for row in &stale[3..] {
            assert!(row.iter().all(|cell| cell.stale));
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn stale_token_rows_carry_an_ellipsis_on_text_only_menus() {
        let rows = usage_table_with_state(&[], &fill(), &table_config(false, false, true), true);
        let lines = table_lines(&rows);
        assert!(!lines[0].contains('…'), "the header is not stale");
        for line in &lines[1..] {
            assert!(line.contains(" …"), "{line}");
        }
    }

    #[test]
    fn loading_is_a_quiet_footer_and_leaves_the_period_selector_alone() {
        let now = SystemTime::now();
        for period in usage::Period::ALL {
            assert_eq!(
                usage_period_title_text(period, now),
                format!(
                    "{}  {} ▾",
                    period.label(),
                    usage_period_range_text(period, now)
                )
            );
            assert_eq!(
                usage_period_row(period, true),
                format!("● {}", period.label())
            );
        }
        let snapshot = fill();
        let fresh = usage_footer(&snapshot, false);
        let loading = usage_footer(&snapshot, true);
        assert_eq!(fresh, cost_note(&snapshot));
        assert!(loading.starts_with(&fresh));
        assert!(loading.ends_with(i18n::text("usage_refreshing_stale")));

        let empty = UsageSnapshot::empty(usage::Period::Day);
        assert!(usage_footer(&empty, true).ends_with(i18n::text("usage_loading")));
    }

    #[test]
    fn period_title_shows_the_current_options_concrete_date_range() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_millis(1_792_150_800_000);
        for period in usage::Period::ALL {
            let range = usage_period_range_text(period, now);
            assert!(!range.is_empty());
            assert_eq!(
                usage_period_title_text(period, now),
                format!("{}  {range} ▾", period.label())
            );
            assert_eq!(
                usage_period_row(period, true),
                format!("● {}", period.label())
            );
        }
        assert!(!usage_period_range_text(usage::Period::Day, now).contains(" – "));
        assert!(usage_period_range_text(usage::Period::LastSevenDays, now).contains(" – "));
        assert_ne!(
            usage_period_range_text(usage::Period::Day, now),
            usage_period_range_text(usage::Period::Yesterday, now)
        );
    }

    #[test]
    fn the_period_rows_mark_exactly_one_period() {
        for period in usage::Period::ALL {
            let lines = usage_period_lines(period);
            assert_eq!(lines.len(), usage::Period::ALL.len());
            let joined = lines.join(" ");
            assert_eq!(joined.matches('●').count(), 1, "{joined}");
            assert_eq!(
                joined.matches('○').count(),
                usage::Period::ALL.len() - 1,
                "{joined}"
            );
            // The marked row is the selected period's own row.
            assert!(
                lines
                    .iter()
                    .any(|line| line.starts_with('●') && line.contains(period.label())),
                "{joined}"
            );
        }
    }
}

#[cfg(test)]
mod usage_format_tests {
    use super::*;
    use crate::model::ProcessUsage;

    /// CPU and memory are off on a fresh install, so a test that is about those
    /// figures has to switch them on the way the settings menu would.
    fn resource_config() -> Config {
        Config {
            show_cpu: true,
            show_memory: true,
            ..Config::default()
        }
    }

    fn instance(usage: ProcessUsage) -> AgentInstance {
        AgentInstance {
            key: "1".into(),
            kind: "Pi".into(),
            label: "Pi (project)".into(),
            pid: 1,
            cwd: None,
            state: AgentState::Working,
            uptime: Duration::ZERO,
            model: None,
            context: None,
            open_url: None,
            automatic_confirmation_mode: false,
            informational: false,
            state_from_session: true,
            usage: Some(usage),
        }
    }

    #[test]
    fn cpu_and_memory_render_for_a_session_private_process() {
        let config = resource_config();
        let row = instance(ProcessUsage {
            cpu: 12.5,
            memory_bytes: 300 * 1024 * 1024,
            shared: false,
        });
        let text = format_instance(&row, &config);
        assert!(text.contains("CPU 12.5%"), "{text}");
        assert!(
            text.contains(&format!("{} 300M", i18n::text("resource_memory"))),
            "a memory figure carries its label so it cannot be read as tokens: {text}"
        );
    }

    #[test]
    fn a_shared_host_row_hides_its_usage_and_carries_no_marker() {
        let config = resource_config();
        let row = instance(ProcessUsage {
            cpu: 1.0,
            memory_bytes: 1024 * 1024,
            shared: true,
        });
        // Host-level figures stay in the summary, so the row shows no numbers
        // and needs no marker to qualify them.
        let text = format_instance(&row, &config);
        assert!(!text.contains("CPU"), "{text}");
        assert!(!text.contains("1M"), "{text}");
    }

    #[test]
    fn deepseek_rows_show_no_usage_even_without_a_shared_host() {
        let config = resource_config();
        let mut row = instance(ProcessUsage {
            cpu: 2.0,
            memory_bytes: 8 * 1024 * 1024,
            shared: false,
        });
        row.kind = "DeepSeek Harness (terminal)".into();
        // DeepSeek figures are only meaningful in the summary, so even a
        // session-private row leaves them out.
        let text = format_instance(&row, &config);
        assert!(!text.contains("CPU"), "{text}");
        assert!(!text.contains("8M"), "{text}");
    }

    #[test]
    fn hidden_resource_rows_render_no_numbers() {
        let config = Config {
            show_cpu: false,
            show_memory: false,
            ..resource_config()
        };
        let row = instance(ProcessUsage {
            cpu: 9.0,
            memory_bytes: 5 * 1024 * 1024,
            shared: true,
        });
        let text = format_instance(&row, &config);
        assert!(!text.contains("CPU"), "{text}");
        assert!(!text.contains("5M"), "{text}");
    }

    #[test]
    fn idle_agents_keep_their_column_and_read_as_placeholders() {
        let rows = usage_table(
            &[],
            &usage::UsageSnapshot::empty(usage::Period::Week),
            &Config {
                show_usage: false,
                ..resource_config()
            },
        );
        // One column per agent plus the row name and the total.
        assert_eq!(rows[2].len(), model::RESOURCE_AGENTS.len() + 2);
        for value in rows[2].iter().skip(1) {
            assert_eq!(value.text, TABLE_EMPTY);
            assert_eq!(value.style, CellStyle::Muted);
        }
    }

    #[test]
    fn a_live_agents_cpu_and_memory_reach_their_column_and_the_total() {
        let mut row = instance(ProcessUsage {
            cpu: 12.5,
            memory_bytes: 300 * 1024 * 1024,
            shared: false,
        });
        row.kind = "Claude".into();
        let rows = usage_table(
            &[row],
            &usage::UsageSnapshot::empty(usage::Period::Week),
            &Config {
                show_usage: false,
                ..resource_config()
            },
        );
        let claude = model::RESOURCE_AGENTS
            .iter()
            .position(|agent| *agent == "Claude")
            .expect("claude column")
            + 2;
        assert_eq!(rows[1][claude].text, "12.5%");
        assert_eq!(rows[2][claude].text, "300M");
        // The total repeats the only used agent, and stays bold.
        assert_eq!(rows[1][1].text, "12.5%");
        assert_eq!(rows[1][1].style, CellStyle::Total);
        // The columns after it stay placeholders.
        assert_eq!(rows[1][claude + 1].text, TABLE_EMPTY);
    }
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    fn request(arguments: &[&str]) -> CliRequest {
        cli_request(
            &arguments
                .iter()
                .map(|value| (*value).to_owned())
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn help_and_version_are_answered_without_starting_the_tray() {
        assert_eq!(request(&[]), CliRequest::Run);
        assert_eq!(request(&["--help"]), CliRequest::Help);
        assert_eq!(request(&["-h"]), CliRequest::Help);
        assert_eq!(request(&["--version"]), CliRequest::Version);
        assert_eq!(request(&["-V"]), CliRequest::Version);
    }

    #[test]
    fn the_documented_options_still_start_the_process_they_name() {
        assert_eq!(request(&["--diagnose"]), CliRequest::Run);
        assert_eq!(request(&["--diagnose", "--with-drivers"]), CliRequest::Run);
        assert_eq!(
            request(&["--diagnose-usage", "--usage-period", "week", "--render"]),
            CliRequest::Run
        );
        assert_eq!(request(&["--diagnose-deepseek-desktop"]), CliRequest::Run);
    }

    #[test]
    fn an_unrecognized_option_is_refused() {
        // These used to fall through to the tray, which aborts in AppKit when
        // the process has no bundle: `--version` printed nothing at all.
        assert_eq!(
            request(&["--versions"]),
            CliRequest::Unknown("--versions".into())
        );
        assert_eq!(request(&["-x"]), CliRequest::Unknown("-x".into()));
        // A Finder launch appends a process serial number on older systems;
        // refusing it would make the app unlaunchable from there.
        assert_eq!(request(&["-psn_0_1234567"]), CliRequest::Run);
    }

    #[test]
    fn every_flag_the_build_reads_is_in_the_usage_text() {
        for flag in CLI_FLAGS {
            assert!(
                USAGE.contains(flag),
                "{flag} is missing from the usage text"
            );
        }
    }
}
