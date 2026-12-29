# Changelog

本项目的所有重要变更都记录在此。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

本文件由 [git-cliff](https://git-cliff.org) 依据提交历史自动生成，请勿手工编辑。
英文版见 [CHANGELOG.en.md](CHANGELOG.en.md)。

## [0.2.52-alpha.2] - 2026-12-29

### 修复

- Publish npm packages when Trusted Publishing is not configured

## [0.2.52-alpha.1] - 2026-12-29

### 修复

- Stop listing desktop sessions twice when the SDK runtime shares the app bundle

## [0.2.50-alpha.8] - 2026-12-20

### 新增

- Redesign the app icon as a horizontal status pod

### 文档

- Simplify READMEs without dropping usage details

## [0.2.50-alpha.7] - 2026-12-18

### 新增

- Convert costs to the menu language's currency and read DeepSeek usage from event logs
- Load token usage on demand with new periods

### 修复

- Read Windows file identity through a stable handle API

## [0.2.50-alpha.5] - 2026-12-17

### 修复

- Keep npm OIDC publishing from using a placeholder token

## [0.2.50-alpha.4] - 2026-12-17

### 文档

- Document npm Trusted Publishing setup

## [0.2.50-alpha.3] - 2026-12-16

### 新增

- Estimate missing token costs from the models.dev price list

## [0.2.49] - 2026-12-16

### 修复

- Keep macOS process scans off the DNS resolver path

## [0.2.48-alpha.2] - 2026-12-03

### 修复

- Never hide conversations the display range keeps

## [0.2.47] - 2026-11-25

### 修复

- Jump to DeepSeek Harness conversations that show a status

## [0.2.46-alpha.2] - 2026-11-22

### 新增

- Monitor Gemini CLI, Grok CLI and Cursor sessions

### 修复

- Stop missing a DeepSeek Harness question that waits for a reply
- Make the waiting-reply state stand out from ready
- Jump to running DeepSeek Harness conversations

### 文档

- Say how to actually run the tray on macOS

## [0.2.46-alpha.1] - 2026-11-18

### 新增

- Install or remove xdg-utils from the settings menu

### 修复

- Keep dialog text in the log when no dialog backend is installed

## [0.2.44-alpha.1] - 2026-11-18

### 新增

- Implement dsh:// handoff via xdg-open and warn about xdg-utils (linux)

### 修复

- Implement Linux dialog backend so "Start at login" works (dialog)
- Implement Linux about dialog via zenity/kdialog (about)

## [0.2.43] - 2026-11-18

### 新增

- Support ARM64 Linux in releases, npm and Homebrew

## [0.2.41] - 2026-11-16

### 新增

- Hide the resource rows by default and label the figures on session rows

### 修复

- Ask for the accessibility grant only when the switch asks for it

## [0.2.40-alpha.1] - 2026-11-16

### 新增

- Jump straight to the DeepSeek Harness conversation a tray row names

## [0.2.38-alpha.5] - 2026-11-13

### 新增

- Draw agent state with one lamp across the tray, menu and row text
- Put the About panel on the spacing grid (about)
- Keep the row text readable on a dark menu
- Merge the resource summary and the token table into one grid

### 文档

- Show the tray menu and the menu bar, with example sessions only
- Describe the merged resource and usage table

## [0.2.38-alpha.4] - 2026-11-11

### 修复

- Stop repeated completion notifications for multi-session agents

## [0.2.38-alpha.3] - 2026-11-10

### 新增

- Rebuild the About panel with product info and project links (about)

## [0.2.38-alpha.2] - 2026-11-08

### 新增

- Log crashes so a silent tray exit can be reported

### 修复

- Refresh the tray menu icons only when their setting changes

### 文档

- Record the Windows tray stability check

## [0.2.38-alpha.1] - 2026-11-05

### 修复

- Check for updates without the anonymous API quota
- Initialise GTK so the Linux tray can start

### 文档

- Record the Linux tray smoke test
- Verify the Linux tray inside a container without a desktop

## [0.2.37] - 2026-11-05

### 文档

- Serve the Homebrew tap from this repository
- Note that the standalone Homebrew tap is archived

## [0.2.36-alpha.2] - 2026-11-04

### 修复

- Count OpenCode reasoning tokens as output in the token table
- Stop the alpha update check from timing out before it reaches the newest build
- Follow the session a Pi process resumes instead of its frozen startup file

## [0.2.36-alpha.1] - 2026-11-03

### 新增

- Notify when a session finishes a turn

## [0.2.35] - 2026-10-27

### 修复

- Answer --version and --help instead of launching the tray

## [0.2.34-alpha.3] - 2026-10-22

### 新增

- Add an alpha update link and a repository copy button to the About panel

## [0.2.34-alpha.2] - 2026-10-22

### 修复

- Stop reporting a queued context notice as a running DeepSeek Harness session

## [0.2.34-alpha.1] - 2026-10-22

### 新增

- Add a period selector to the token usage table

## [0.2.33] - 2026-10-20

### 新增

- Move the CPU/memory summary total to the last column
- Lay the token usage table out with the agents in columns
- Name the token periods today, this week and this month
- Show the output count alone because output has no cache to hit
- Show a spinner where the period name goes while the token table loads

### 修复

- Line up the summary columns and read idle agents as --/--
- Give each macOS table its own tab stops so its header lines up
- Read an empty output cell as a single dash
- Show the token usage switch with its real check state

## [0.2.32-alpha.5] - 2026-10-19

### 新增

- Add a per-agent token usage table with day/week/month totals

## [0.2.32-alpha.4] - 2026-10-16

### 新增

- Show DeepSeek CPU and memory only in the resource summary

### 文档

- Drop the duplicated curl install command

## [0.2.32-alpha.2] - 2026-10-15

### 修复

- Gate process_tree_pids to macOS

## [0.2.32-alpha.1] - 2026-10-15

### 新增

- Report per-session CPU/memory and a per-agent resource summary

## [0.2.31] - 2026-10-12

### 修复

- Key every settings menu symbol by its owning submenu

### 文档

- Add an English changelog alongside the Chinese one

## [0.2.30] - 2026-10-10

### 新增

- Unify every conversation row as Kind (project) · title

### 修复

- Gate the macOS-only dsh classification test to macOS
- List DeepSeek conversations only while something drives them

## [0.2.29] - 2026-10-09

### 修复

- Recognize the npx dsh shim, and treat dsh web as profile-wide

## [0.2.29-alpha.2] - 2026-10-09

### 新增

- Configure the hosted and DeepSeek ranges separately, name each form
- Report the terminal and desktop forms' absence separately
- Name the conversation a terminal row is driving
- One row per DeepSeek Harness conversation, navigating where it lives

### 修复

- Measure a desktop conversation's duration from its turn, not its age
- Restore the ChatGPT range label and pin the two ranges as independent data
- Recognize the dsh CLI running under Node
- Recognize the dsh CLI by its package, not by one install shape
- Do not list sessions the runtime itself no longer serves
- Recognize the global dsh shim, so a live CLI is not reported as stopped
- List only the conversations the desktop application itself shows
- Do not list conversations the user archived
- List conversations whether or not the desktop application is running
- A conversation with no window open navigates to the CLI's web UI
- Detect a refused browser authorization, and drop the inverted fallback
- Restore the non-macOS build after the desktop-row refactor

## [0.2.29-alpha.1] - 2026-10-09

### 新增

- Support the DeepSeek Harness desktop app
- Make a profile format change visible instead of silent

### 修复

- Derive desktop state from the projection on every scan
- Detect a pending question as waiting for a reply
- Clear a decided approval as soon as the log moves
- Detect a failure from the retry record the log actually carries
- Report an offline failure instead of treating a closed turn as recovery
- An attempt that was started is not evidence of recovery
- Build on Windows and Linux (moved value in the sysinfo scan)

### 变更

- Derive log state from a timeline instead of matching event names

## [0.2.28] - 2026-09-26

### 新增

- Foreground the owning terminal window on windows and linux

### 修复

- Import AttachThreadInput from the threading module
- Treat the windows lock violation as a held instance lock
- Resolve Codex rollouts held by the app-server daemon

### 文档

- Add windows and linux terminal focus verification steps

## [0.2.27-alpha.1] - 2026-09-21

### 修复

- Rebind Pi sessions after /new
- Refresh Codex rollouts for long-lived host apps

## [0.2.24-alpha.2] - 2026-09-16

### 修复

- Report failed Codex turns as errors

## [0.2.24-alpha.1] - 2026-09-13

### 文档

- Align README with current implementation
- Restore v0.2.23 in README after the docs merge

### merge

- Align README with current implementation

## [0.2.23] - 2026-09-11

### 新增

- Toggle the Claude collector from its menu row
- Add eleven more interface languages
- Make the follow-system language row self-explanatory

### 修复

- Stabilize Codex terminal approval detection
- Reset Codex session state on turn abort

## [0.2.22] - 2026-09-10

### 新增

- Check for updates from the About panel

## [0.2.21] - 2026-09-10

### 新增

- List a host's active conversations as separate rows
- Let the user pick the ChatGPT conversation window

### 修复

- Keep internal Codex threads out of the tray
- Show which ChatGPT conversation range is selected
- Do not let an interrupted tool call pin Pi to Working
- Report the application when no conversation is in range

## [0.2.20] - 2026-09-10

### 新增

- Open the hosted session's own conversation on click

### 修复

- Distinguish app-hosted agent sessions from standalone ones
- Recognize a host's pending permission request as waiting

## [0.2.19] - 2026-09-10

### 新增

- Replace NSAlert with a custom padded panel (about)

### 修复

- Resolve Pi context windows from the catalog store
- Use argument-less selectors for panel buttons (about)

## [0.2.18] - 2026-09-09

### 新增

- Center the About panel content

## [0.2.17] - 2026-09-09

### 新增

- Auto-repoint the Claude statusline on startup

### 修复

- Brace APP_ASSET in install.sh so CJK locales do not abort it

## [0.2.16] - 2026-09-09

### 新增

- Add an About dialog to the tray menu

### 修复

- Keep a brand-new Pi session from inheriting a stale session's state
- Keep Claude awaiting-reply visible across the turn_duration marker

### 文档

- Move install docs up and remove personal info from the repo
- Per-method 'add to applications' guidance, curl section first

## [0.2.15] - 2026-09-08

### 新增

- Add a stopped-agent display toggle
- Ship a traffic-light app icon on macOS, Windows and Linux
- Install Linux desktop icons and a launcher entry

### 修复

- Keep Pi sessions in the same directory independent
- Auto-resolve the latest version in install scripts

### 文档

- Move installation and usage docs right after the intro

## [0.2.14] - 2026-09-07

### 修复

- Prioritize Codex confirmation prompts
- React promptly to Codex approval review
- Retain structured Codex approval detection

### 文档

- Split npm and Bun installs and document per-platform app installation
- Restructure install/usage docs with copy-friendly command blocks
- Drop the centralized upgrading section

## [0.2.13] - 2026-09-06

### 修复

- Stop treating non-agent shells and errored Pi turns as working

### 文档

- Add uninstall instructions for every channel

## [0.2.12] - 2026-09-06

### 文档

- Rename implementation heading; ci: fix Windows zip packaging and Linux libxdo

## [0.2.11] - 2026-09-05

### 修复

- Drop checkmark text prefixes from selectable menu rows
- Mark Pi working as soon as a user message starts a turn

### 文档

- Describe the repository on its own terms
- Add English README with language switcher

## [0.2.10] - 2026-09-05

### 新增

- Initial AgentStatusIndicator implementation
- Integrate Claude context statusline
- Add localized tray status UI
- Show last tray refresh time
- Add detector restart action
- Add native actionable notifications
- Load startup agent immediately
- Localize notification reminders
- Refresh system language automatically
- Add cross-platform startup entries
- Package macOS app bundle
- Use native macOS menu symbols
- Monitor Pi agent sessions
- Add notification type preferences

### 修复

- Retain macOS process metadata on lsof races
- Prevent duplicate tray instances
- Request notification permission before enabling
- Bind macOS bundle identifier
- Present actionable notifications in foreground
- Sharpen native tray status icons
- Synchronize resumed agent sessions
- Localize dynamic menu labels
- Gray out notification preferences until notifications are enabled

### 变更

- Bound session analysis caches

### 文档

- Clarify cross-platform startup support

