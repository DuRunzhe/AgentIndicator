# AgentStatusIndicator

**中文** | [English](README.en.md) | [变更日志](CHANGELOG.md) | [Changelog (EN)](CHANGELOG.en.md)

面向 AI Coding Agent 的原生托盘监控器（macOS 优先，同时支持 Windows / Linux）。监控 Claude Code、Codex CLI、OpenCode、Gemini CLI、Grok CLI、Cursor（编辑器与 `cursor-agent` CLI）、DeepSeek Harness 与 Pi：进程存活时按项目列出多个会话，以**等待确认 → 等待回复 → 进行中 → 就绪 → 异常 / 已停止**六态汇总；识别 error、failed、aborted 与断连信号。点击会话行跳回对应终端、浏览器或桌面窗口，需要人工介入时发送原生系统通知。

源码与发布：<https://github.com/DuRunzhe/AgentIndicator>

## 界面

### 托盘菜单

每行行首是六态状态灯，行文本与灯同色；下方是 Token 用量表与设置入口（CPU、内存行默认关闭，可在“设置 → 显示配置”打开）。

![托盘菜单（浅色外观）](docs/images/menu-light.png)

深色外观下菜单内容相同，只是行文本整体提亮，图标保持原色。

![托盘菜单（深色外观）](docs/images/menu-dark.png)

### 系统栏

菜单栏只占一个状态项：图标取当前最高优先级状态，文字是该状态的会话数，同一时刻只显示一种。

![系统栏在各状态下的样子](docs/images/menubar.png)

> 以上不是截图，而是按真实绘制逻辑渲染的示意图；项目名、会话标题与数字均为示例。

## 安装

当前已发布 **v0.2.52-alpha.1**：macOS arm64 提供 Developer ID 签名并公证的 `.app`，x86_64 macOS、Windows、Linux（x86_64 / ARM64）二进制与 npm 包由 [release workflow](.github/workflows/release.yml) 产出。

### curl（macOS / Linux）

```bash
curl -fsSL https://raw.githubusercontent.com/DuRunzhe/AgentIndicator/main/scripts/install.sh | sh
# 指定版本：
curl -fsSL https://raw.githubusercontent.com/DuRunzhe/AgentIndicator/main/scripts/install.sh | VERSION=0.2.52-alpha.1 sh
# 指定安装目录：
curl -fsSL https://raw.githubusercontent.com/DuRunzhe/AgentIndicator/main/scripts/install.sh | PREFIX=/usr/local/bin sh
```

不设 `VERSION` 时脚本依次查询 GitHub API、releases 重定向与 npm registry 取最新版本，三条路径都不可达时才需手动指定；更新时重跑安装命令即可。macOS（Apple Silicon）会同时下载公证 `.app` 并安装到 `/Applications`（不可写时回退 `~/Applications`），可用启动台或 `open -a AgentStatusIndicator` 启动；命令行二进制装到 `${PREFIX:-$HOME/.local}/bin`。macOS x86_64 不随 Release 发布公证 `.app`，只要 `.app` 请改用 npm 或 Bun。Linux 按 `uname -m` 选择架构，并写入 `$XDG_DATA_HOME/applications/agent-status-indicator.desktop`（默认 `~/.local/share`）及 `icons/hicolor/…` 图标；桌面环境需支持 AppIndicator / StatusNotifier。

### npm / Bun（跨平台）

```bash
npm install -g agent-status-indicator       # 更新：npm update -g agent-status-indicator
bun install -g agent-status-indicator       # 更新：bun update -g agent-status-indicator
```

npm 包内置各平台预编译二进制，不需要 Rust 或 Node 原生工具链；macOS（Apple Silicon）包含公证 `.app`，不会被 Gatekeeper 拦截。Bun 直接读取 npm registry，全局目录默认 `$(bun pm root -g)`，命令入口在 `~/.bun/bin`。装完即可用 `agent-status-indicator` 启动托盘。

### Homebrew（macOS / Linux）

tap 就是本仓库，`Formula/agent-status-indicator.rb` 随版本提交。Homebrew 7 的第三方 tap 首次使用需注册并信任（记在 `~/.homebrew/trust.json`，可用 `brew untrust DuRunzhe/agentindicator` 撤销）：

```bash
brew tap DuRunzhe/agentindicator https://github.com/DuRunzhe/AgentIndicator
brew trust DuRunzhe/agentindicator
brew install DuRunzhe/agentindicator/agent-status-indicator
brew update && brew upgrade DuRunzhe/agentindicator/agent-status-indicator
```

旧 tap `DuRunzhe/tap` 已归档、固定于最后一版，不再更新；迁移时先 `brew uninstall DuRunzhe/tap/agent-status-indicator`、`brew untap DuRunzhe/tap`，再按上面安装。macOS 与 Linux x86_64 / ARM64 都可用；Linux 公式会自动安装 `libayatana-appindicator`（带 GTK3），官方二进制基于 Ubuntu 24.04，需要 glibc 2.39+（Ubuntu 24.04+、Debian 13+）。

Homebrew 只安装**命令行二进制**（`$(brew --prefix)/opt/agent-status-indicator/bin/agent-status-indicator`，`$(brew --prefix)/bin/agent-status-indicator` 是其符号链接），**不含 macOS `.app`**。直接运行 `agent-status-indicator`，在“设置”打开「开机自启」，或 `brew services start agent-status-indicator`；需要 Launchpad / Spotlight 的 `.app` 请改用 npm / Bun，并卸载 Homebrew 版本。Linux 的 brew 安装不写桌面入口，需在桌面会话中直接运行或使用应用内「开机自启」；不推荐 `brew services`（systemd user unit 不继承桌面显示变量）。

### Windows

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://raw.githubusercontent.com/DuRunzhe/AgentIndicator/main/scripts/install.ps1 | iex"
winget install --id DuRunzhe.AgentStatusIndicator     # 合入 microsoft/winget-pkgs 后可用
winget upgrade --id DuRunzhe.AgentStatusIndicator
```

PowerShell 脚本把二进制放在 `%LOCALAPPDATA%\Programs\AgentStatusIndicator\agent-status-indicator.exe` 并加入用户 PATH，但不创建开始菜单快捷方式；更新时重跑安装命令。「开机自启」可在应用设置中开启。winget 合入后自行管理文件位置并注册开始菜单入口。

### GitHub Release

从 <https://github.com/DuRunzhe/AgentIndicator/releases> 下载对应平台的 `tar.gz` / `zip` 或 npm `tgz`；安装脚本会校验随资产发布的 `.sha256`。`tar.gz` / `zip` 只含命令行二进制；公证 `.app` 以 darwin-arm64 的 `*.app.tar.gz` 单独发布（npm `tgz` 也含一份），macOS Apple Silicon 用上方 curl 命令会自动装好。手动解压时请自行决定安装位置及是否创建开始菜单 / desktop entry。

### 添加到系统应用（可选）

- **macOS（Apple Silicon）**：curl 安装自动完成；npm / Bun 安装后可复制包内公证的 `.app`，更新前先删除 `/Applications` 的旧副本：

  ```bash
  cp -R "$(npm root -g)/agent-status-indicator/app/darwin-arm64/AgentStatusIndicator.app" /Applications/
  # Bun 用 $(bun pm root -g) 替换 $(npm root -g)
  open -a AgentStatusIndicator
  ```

- **Windows**：为开始菜单创建快捷方式（npm 用 `$(npm root -g)`；Bun 换 `$(bun pm root -g)`）：

  ```powershell
  $exe = "$(npm root -g)\agent-status-indicator\bin\win32-x64\agent-status-indicator.exe"
  $ws = New-Object -ComObject WScript.Shell
  $lnk = $ws.CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\AgentStatusIndicator.lnk")
  $lnk.TargetPath = $exe
  $lnk.Save()
  ```

- **Linux**：curl 安装会自动写 desktop entry；npm / Bun 可手动写入。目录名 x86_64 为 `linux-x64`，ARM64 / aarch64 为 `linux-arm64`（`ROOT="$(npm root -g)"`；Bun 用 `$(bun pm root -g)`）：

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

## 使用

```bash
agent-status-indicator
```

| 选项 | 作用 |
|---|---|
| `--version` / `-V` | 打印版本（如 `agent-status-indicator 0.2.52-alpha.1`），不启动托盘 |
| `--help` / `-h` | 打印全部参数；不认识的参数以退出码 2 拒绝，不会静默走启动托盘路径（无 app bundle 时会在 AppKit 内崩溃） |
| `--diagnose` | 打印探测到的 Agent、会话与状态，不启动托盘 |
| `--diagnose-deepseek-desktop` | 只诊断 DeepSeek Harness 桌面端：宿主进程、所用 `DSH_HOME`、读到的会话、一次缓存扫描的冷读 / 稳态耗时 |
| `--diagnose-usage [--usage-period day\|yesterday\|last7\|week\|month] [--render]` | 打印用量表 JSON；`--usage-period` 换周期，`--render` 输出与菜单一致的表格（默认 day），不启动托盘 |
| `--debug-ui` | 把托盘 UI 状态写入 `~/.agent-status-indicator-ui.json` |
| `--check-update` | 查询 GitHub 最新版本并打印结果，不启动托盘 |

### 会话、状态与通知

- 单击托盘图标打开菜单。每行格式 `Kind (项目) · 标题`（标题未知时只留 `Kind (项目)`，超过 24 字符截断），按“等待确认 → 等待回复 → 进行中 → 就绪”排序，附带模型、上下文、运行时长与 CPU/内存（`· CPU 12.5% · 内存 300M`，带标签不会和下方 Token 数字混淆）。点击存活实例可跳到终端、浏览器会话或 DeepSeek Harness 桌面窗口。
- 六态灯：等待确认是琥珀色圆环加中心点，等待回复是更醒目的橙色同形，进行中为蓝色圆环加中心点，就绪为绿色实心圆加对勾，已停止为灰色实心圆，异常为红色实心圆加感叹号。行文本与灯同色，浅色菜单加深、深色菜单提亮，两种外观对比度都 ≥ 4.5:1；等待回复比常规加深色更亮一档，优先于就绪绿色。菜单栏图标复用同一套灯，忙碌时只有中心点按 2 秒节拍呼吸，尺寸与颜色不变；空列表是空心灰环，未运行 Agent 的列显示 `--`。
- 通知默认关闭；在“设置 → 通知”开启并选择等待确认、等待回复、任务完成、自动确认模式下的通知。等待提醒为 0/60/180 秒；任务完成通知是「进行中 → 就绪」时的一次性通知，不参与等待提醒。
- 「设置」有九项显示选项（时长、模型、上下文占比 / 已用 / 总量、CPU、内存、Token 用量、已停止 Agent）、语言、开机自启、DeepSeek 浏览器标签页复用，以及 DeepSeek Harness 分组（会话显示范围子菜单、会话级跳转开关、辅助功能授权入口）。「关于」面板每次打开都会检查 GitHub 最新版本：有新版本时更新按钮变为 `更新到 x.y.z`，安装显示进度并自动重启；「更新到 Alpha 版」走 alpha 通道（含预发布版）且无快捷键，不会抢占正式版更新按钮的位置。面板包含图标、名称、版本、简介、更新按钮、Alpha 链接、项目主页 / 问题反馈 / 版本发布链接、版权与居中 Close 按钮；链接用系统链接色、无下划线，间距都在 4px 网格上。
- 点击设置里的 Claude 上下文采集菜单项可安装 / 卸载采集器：安装会配置 `statusLine` 并保留转发原有命令，卸载恢复原配置。
- 会话显示范围分两组独立配置：`ChatGPT / Cursor 会话显示范围`（同时作用于 ChatGPT 托管会话与 Cursor 编辑器 Composer）与 `DeepSeek Harness → 会话显示范围`；各含 15 分钟 / 1 小时 / 12 小时 / 24 小时（默认）/ 全部，分别持久化为 `conversation_window` 与 `deepseek_desktop_window`，互不影响。进行中、等待确认、等待回复、异常会话始终保留。CPU / 内存按会话整棵进程树汇总（macOS 复用 `ps` 的 `pcpu`/`rss` 采样，Windows/Linux 用已刷新的 `sysinfo` 快照，无额外进程）；ChatGPT、Cursor 编辑器、DeepSeek Harness 桌面端这类一个进程承载多会话的宿主行只有宿主级数值，DeepSeek 各会话行也不显示，仅计入汇总。

### DeepSeek Harness 桌面端

DeepSeek Harness 桌面端（Electron，`DeepSeek Harness.app`）用一个进程承载所有打开的会话；托盘读取该进程 profile 的会话投影缓存（`DSH_HOME/storages/session_projcache/sessions`），每个会话单独一行（标题、项目、模型、上下文），所选范围保留的会话全部展示，没有行数上限。终端 `dsh` 进程按项目读 `~/.dsh/sessions`；终端与桌面端不区分形态，同一会话始终一行，点击时按当前驱动方决定跳 `dsh web` 还是桌面窗口。

投影缓存看不到的信号从会话事件日志补齐：未决确认提示 → 等待确认；未回答的提问（工具提问，或一轮结束时助手最后一句是问句）→ 等待回复；失败 / 断连 → 异常；`approval: never` → 自动确认模式，不再重复提醒。等待确认、等待回复、异常的会话始终优先。桌面端的投影状态用未完成 `openStep` / `pendingCalls` 判进行中，`userQuestions.active` / 未回答的 `ask_user_question` / 最后一条助手消息以问号结尾判等待回复，其余为就绪。

点击任意行会按本机能力逐级跳转：① 原生 `dsh://session/<id>`（上游 shell 目前只认 `dsh://open`，这一级按版本号预判、默认未启用；行上地址已是该形状，上游放行后改一个常量即可）；② 借助 macOS 辅助功能按下应用侧栏的同一会话行，并用窗口标题确认；③ 只把窗口带到前台（`dsh://open`，可还原最小化、重建关闭的窗口）。第 2 级需要系统授权，统一收在「设置 → DeepSeek Harness」：未授权时授权入口可点击，会先弹系统提示（提示里的“打开系统设置”直达面板）；授权后同一行变成「打开辅助功能设置」，随时可回面板。授权只在用户主动要功能时请求：启动托盘不弹提示，点击会话行也不会插确认框；只有未授权时打开「会话级跳转」开关或点击授权入口才触发。每个签名系统提示只出现一次，因此首次只弹提示，之后再点直接开面板；未授权或找不到会话则退化为第 3 级。关闭「会话级跳转」则固定第 3 级。

### Token 用量与费用

会话列表下方是**资源与用量表**：行为 `CPU`、`内存`、`输入`、`命中`、`输出`、`费用`；列是行名、**总计**、Claude / Codex / OpenCode / DeepSeek / Pi / Gemini / Grok / Cursor。总计紧跟行名，表头与 `--` 占位用淡灰，总计列加粗并用等宽数字，资源行与用量行共用一套列宽对齐。CPU / 内存是实时进程树数值；用量行来自所选周期，表头上方一行 `当日 / 昨日 / 最近七天 / 当周 / 当月 ▾`（一级菜单中的周期标题在当前选项右侧固定显示本地日期区间，如 `最近七天  2026-12-12 – 2026-12-18`），相关配置见上文。`输入` 含缓存读 / 写，`命中` 是输入中缓存读的百分比（输入为 0 时留空；Cursor 无缓存分项，命中显示 `--` 且不计入总计命中率），`输出` 含推理 token；无数据为 `--`。ChatGPT 与 Codex 合并为一列，同进程的宿主会话按进程去重；未运行的 Agent 仍保留列。CPU / 内存 / Token 用量各自有显示开关，一个开关同时控制表行与会话行尾部的同一数值（首次安装或旧配置默认关闭 CPU、内存）。

**按需加载**：只在托盘图标悬停 / 点击（打开菜单意图）、切换周期、重新开启「Token 用量」或选择「刷新」时才重算；菜单关闭不轮询，启动不加载用量数字和价目表，价格与汇率刷新只在实际扫描后触发（Linux AppIndicator 无托盘悬停 / 点击事件，启动时先加载一次，之后由菜单操作触发）。扫描中表格下方说明行显示弱提示「正在加载用量…」（有旧快照时为「正在更新用量… 当前为上次结果」）；Token 与费用行保留旧数字但整块降为次级文字色（非 macOS 会在首列加 `…`），CPU / 内存保持正常。不写用量账本，只有内存里的按日分桶缓存（按 mtime + 长度失效；DeepSeek 按完整 zstd 帧增量读取并保留已消费偏移、文件身份 / 前 8 字节锚点及已计 `seq`，截断或改写时从头重读；只解压新增帧）。稳态一轮约 2 ms。

| Agent | 数据来源 | 周期归属 |
|---|---|---|
| Codex | rollout 的 `token_count`（线程累计值取差，并读 `state_*.sqlite` 线程总量） | 事件时间戳 |
| Claude Code | transcript 每条 assistant 的 `usage`（按 `message.id` 去重） | 记录时间戳 |
| Pi | session JSONL 每条 assistant 的 `usage` / `cost`（按 `responseId` 去重） | 记录时间戳 |
| OpenCode | `opencode.db` 的 `message` 表一条聚合 SQL（含真实 `cost`） | `time_created` |
| DeepSeek Harness | 事件日志 `~/.dsh/sessions/*/session-*/session.v4.jsonl.zstd` 的每条 `assistant/message.usage`（模型取 `data.message.source.model`）；无日志时回退投影缓存 `rows.tokenUsage.totals`（按会话最后活跃归属） | 事件时间戳 |
| Gemini CLI | session JSON 的每条 `gemini` 消息：`input` + `tool` 计输入，`cached` 为缓存读，`output` + `thoughts` 计输出，`model` 用于估价 | 记录时间戳 |
| Grok CLI | `updates.jsonl` 的 `turn_completed.usage`（按 `prompt_id` 去重，`costUsdTicks` 换算金额） | 事件时间戳 |
| Cursor 编辑器 | `state.vscdb` 的 `bubbleId:*` 每条 `tokenCount`（input/output，无缓存与费用；模型取气泡 / composer 的 modelName） | 消息 `createdAt` |
| Cursor CLI | `store.db` 不记录 token，CLI 不贡献该列；CPU / 内存仍正常汇总 | — |

**费用**：本地记录有正数 `cost` 时直接采用（OpenCode、Pi、Grok）；Pi 认不出模型时写的 `cost.total=0` 不算记录价，会交给 models.dev 估算，除非 `totalFromProvider` 为真（供应商确认免费）。无 `cost` 的记录按模型和四类 token（未缓存输入、缓存读、缓存写、输出）× [models.dev](https://models.dev) 公开单价估算；估算带 `≈`，没有 `≈` 的是记录金额。匹配模型时优先该 Agent 对应的 provider（Claude Code → anthropic、Codex → openai，…），其次按模型家族或 canonical provider。价目表从 `https://models.dev/api.json` 每日刷新，缓存在系统缓存目录的 `agent-status-indicator/models-dev-prices.json`（失败沿用旧缓存），表下注明来源与日期。估价用基础 token 单价，不含阶梯 / 上下文加价、时段折扣、搜索等账单费用，也不是官方账号账单；匹配不到模型或价格的部分保持 `--`。`--diagnose-usage [--usage-period day|yesterday|last7|week|month] [--render]` 可打印与表格一致的内容，便于与各 Agent 自带 `/stats` 对数。

**币种**跟随菜单语言：英文 USD `$`，简体中文 CNY `¥`，繁体中文 TWD `NT$`，日文 JPY `¥`，韩文 KRW `₩`，印尼文 IDR `Rp`，马来文 MYR `RM`，越南文 VND `₫`，西 / 法 / 意 / 德 EUR `€`，俄文 RUB `₽`，土耳其文 TRY `₺`；符号位置、小数位、千分位按该语言写法（日元、韩元、印尼盾、越南盾无小数）。汇率从 `https://open.er-api.com/v6/latest/USD` 每日刷新，缓存在 `agent-status-indicator/fx-rates.json`；失败沿用旧表，完全没有时回落到记录本身单位 `US$`（英文 `$`），表下追加币种与汇率日期。价目仍是 models.dev 的美元单价，使用的是公开参考汇率而非账单汇率。

## 卸载

各安装渠道互不影响，只需卸载实际用过的渠道：

| 渠道 | 卸载命令 |
|---|---|
| Homebrew | `brew uninstall DuRunzhe/agentindicator/agent-status-indicator`（启动过服务先 `brew services stop agent-status-indicator`） |
| npm | `npm uninstall -g agent-status-indicator` |
| Bun | `bun remove -g agent-status-indicator` |
| curl | `rm -f ~/.local/bin/agent-status-indicator`（用了 `PREFIX` 则删对应目录里的文件） |
| winget（合入后） | `winget uninstall --id DuRunzhe.AgentStatusIndicator` |

应用内开启的开机自启会留下 LaunchAgent，卸载后清理：`launchctl bootout "gui/$(id -u)/com.agentstatusindicator.app" 2>/dev/null || true`，再 `rm -f ~/Library/LaunchAgents/com.agentstatusindicator.app.plist`。配置文件位于 macOS `~/Library/Application Support/agent-status-indicator/config.json`、Linux `${XDG_CONFIG_HOME:-$HOME/.config}/agent-status-indicator/config.json`、Windows `%APPDATA%\agent-status-indicator\config.json`；可删，会话文件无需清理。

## 实现

核心是 **Rust 单进程 + `tray-icon` 原生系统托盘**。直接运行二进制或 `.app` 无需 Node.js；通过 npm / Bun 启动时多一个常驻 Node 包装进程。选型理由：WebView 会增加渲染进程和几十到上百 MB 内存，纯 Swift 不能共享 Windows / Linux 实现；Rust 同时做到原生菜单、单二进制与低常驻占用。

```text
系统进程表 / Claude / Codex / Gemini / Grok / Cursor state DB /
OpenCode SQLite / DeepSeek 进程与桌面缓存
  └─> 每 2 秒增量采集 ─> 状态优先级引擎 ─> 原生托盘菜单
                                        ├─> 原生系统通知
                                        └─> 终端 / 浏览器 / 桌面聚焦
```

状态优先级：等待确认 → 等待回复 → 进行中 → 就绪 → 已停止。工具调用按 ID 配对，只有未完成的 `request_user_input` / `AskUserQuestion` 判等待回复，显式提权或完整终端确认提示判等待确认。

**各 Agent 的判定差异**：

- **Gemini CLI、Grok CLI、Cursor CLI** 共用按项目绑定会话的规则：每个进程绑定自己的会话文件、工具调用按 ID 配对、未完成判进行中。Gemini 的 `awaiting_approval` 直读等待确认；Grok `updates.jsonl` 的 `pending_interaction` 为等待、`turn_completed`（可带 `error_kind`）为结束；Cursor CLI（`cursor-agent`，也链接为 `agent`）的 `store.db` 没有审批 / 错误字段，只由工具配对和进程活跃度判定。Gemini / Grok 还有无写入回退：分别 5 分钟 / 1 分钟无新记录时交回进程活跃度，避免中断后永久停在“进行中”。
- **Cursor 编辑器**读 `globalStorage/state.vscdb` 的 `composerData:<id>` 与 `bubbleId:<id>:*`：`status`、`generatingBubbleIds`、`modelConfig`、`contextTokensUsed` / `contextTokenLimit` 与气泡文本、工具状态、`tokenCount` 合成状态 / 标题 / 模型 / 上下文 / 用量；`workspaceStorage/*/workspace.json` 归属项目；工作区头部 `hasBlockingPendingActions` 判等待确认。一个 Electron 进程承载全部 Composer，行上 CPU / 内存共享宿主值；已结束 Composer 与 ChatGPT 托管会话共用「ChatGPT / Cursor 会话显示范围」。
- **通用判定**：DeepSeek 桌面端及其它事件日志先把事件类型归为语义角色（turn 起止、进展、失败、审批、提问、无关、未知）的一张表，再交给按序号排序的时间线状态机，而不是把事件名硬编码到判定分支。失败是日志中的一个位置而非锁存：`llm/retry` 的 `retry >= maxRetries` 记为失败，只有出现“对话确实往前走”的事件才恢复（`step/end` / `turn/end` 有意不算，因为失败的轮次会自己关闭，离线会话正停在这里；这些字段语义来自插件自身重试预算）。日志没有 error 事件（`agent/error` 是总线事件、不落盘），所以失败只能由重试推导。未知事件会被计数而不是静默忽略：事件类型表覆盖 `dsh-session` 官方清单的全部 59 类，`--diagnose-deepseek-desktop` 输出每个会话的 `unknownEvents`。解析对格式容错，但投影版本不符、结构改名、JSON 不可读、重试预算缺失、profile 目录不存在等都计入格式健康度，并在菜单显示灰色告警（如「DeepSeek Harness 设定档格式已变更 (N)」）；`scripts/verify-format-mutations.sh` 用 6 种上游格式变异验证。终端与桌面读取器共用同一份事件分类与时间线。

### 依赖

| 依赖 | 用途 | 常驻额外进程 |
|---|---|---:|
| Rust 标准库 + `crossbeam-channel` | 采集 / UI 解耦 | 0 |
| `tray-icon` + `winit` | macOS / Windows / Linux 原生托盘与事件循环 | 0 |
| `sysinfo` | 一次刷新进程树 | 0 |
| `serde_json` | 增量解析 JSON / JSONL | 0 |
| `zstd` | 内置流式解压 DeepSeek 事件日志的 zstd 帧 | 0 |
| `objc2-user-notifications` | macOS `UNUserNotificationCenter` 通知与点击回调 | 0 |
| `windows` | Windows WinRT Toast 通知与前台激活回调 | 0 |
| `notify-rust`（zbus 后端） | Linux Freedesktop D-Bus 通知与“打开会话”动作 | 0 |

Linux 桌面环境需提供 AppIndicator / StatusNotifier 支持（GNOME 需 AppIndicator 扩展）；官方 Linux 产物基于 Ubuntu 24.04，x86_64 与 ARM64 共用 glibc 2.39+ 基线。Windows 用系统通知区域，macOS 用 `NSStatusItem`。

### 性能验收指标

以 release 构建、10 个活跃 Agent、累计 1 GB 会话日志为压力场景：

| 指标 | 目标 | 说明 |
|---|---:|---|
| 稳态 RSS（macOS） | ≤ 35 MB | 单二进制，无解释器 / 渲染进程 |
| 空闲平均 CPU | ≤ 0.5% | 2 秒采集，无每秒进程拉起 |
| P95 状态发现延迟 | ≤ 2.5 秒 | 当前约 2 秒轮询 |
| 托盘菜单打开 P95 | ≤ 50 ms | UI 不等待采集与磁盘读取 |
| 稳态磁盘写入 | 0 B/s | 状态在内存；仅配置与每天一次的公开价目缓存落盘 |
| 长日志每轮读取 | 仅新增字节 | DeepSeek 事件日志用已消费压缩偏移 + 文件身份 / 锚点，只解压新增 zstd 帧 |
| 桌面端会话扫描 | ≤ 3 ms | 无变化时只 stat（实测 0.03–0.10 ms，0 次解析） |
| 桌面端单会话变化 | ≤ 15 ms | 投影缓存整篇重写，单篇 2–25 KB，实测约 11 ms 解析 |
| 安装体积 | ≤ 15 MB（压缩后） | 单个 strip + LTO 二进制 |

以上是验收目标；当前 release workflow 不自动测量，也不阻止超预算的发布。

### 当前实现进度

- [x] 单进程原生托盘；Claude / Codex / OpenCode / Gemini / Grok / Cursor / DeepSeek 多实例发现；进程树活跃判定、2 秒异步刷新、六态模型（含异常）；原生动态菜单、汇总图标、npm / Homebrew 发布骨架
- [x] 六态状态灯：菜单栏图标、会话行与空列表共用同一套绘制与调色板，行文本与灯同色
- [x] Claude / Codex 逐字节增量 transcript 解析、工具 ID 配对、模型与上下文；OpenCode SQLite 状态、模型与上下文读取
- [x] Gemini CLI：按 `projects.json` 定位 `~/.gemini/tmp/<项目>/chats`，兼容整篇 JSON 与追加式 JSONL，读取工具审批、模型、上下文与用量
- [x] Grok CLI：按 `$GROK_HOME/sessions/<编码项目>/<会话>` 绑定，从 `updates.jsonl` 的 `turn_completed` / `pending_interaction` 判状态，读取标题、模型、上下文与用量
- [x] Cursor CLI：`~/.cursor/chats/<工作区>/<会话>/store.db`，工具配对判状态，读标题与模型（不记录 token）；Cursor 编辑器：全局 `state.vscdb` 的 `composerData` / `bubbleId` 判状态并读标题、项目、模型、上下文与 bubble 用量
- [x] DeepSeek projection / session 状态、等待信号、模型与上下文；DeepSeek Harness 桌面端：宿主进程识别、多会话状态、事件日志补齐等待 / 异常、自动确认模式、按会话范围过滤（全部保留，无行数上限）
- [x] DeepSeek Harness 桌面端会话级跳转：原生 `dsh://session/<id>`（按版本预判）→ 辅助功能按侧栏会话行并用窗口标题校验 → `dsh://open` 聚焦窗口；设置含开关与授权入口
- [ ] DeepSeek Harness 原生会话路由（依赖上游：shell 只处理 `dsh://open`；放行后把 `NATIVE_ROUTE_MIN_VERSION` 设为该版本即可）
- [x] Codex Terminal 确认界面与后台任务正向状态纠正
- [x] 等待态原生通知与 0/60/180 秒提醒；点击通知聚焦终端或 DeepSeek 浏览器会话；任务完成一次性通知可单独开关
- [x] macOS 按 TTY 精确定位 Terminal / iTerm 标签页；macOS LaunchAgent、Windows Startup、Linux XDG autostart 登录启动
- [x] 原生设置菜单、九项显示配置（含 CPU、内存独立开关、按 Agent 的资源与用量表）、macOS 登录启动设置
- [x] Token 用量表：按 Agent 展示输入 / 命中、输出、费用与总计，支持五个周期、按需加载、估算与币种换算
- [ ] Windows / Linux 对既有终端窗口的精确聚焦（已实现：Windows 走 Win32 还原并置前所属终端窗口，Linux 沿进程树定位终端模拟器窗口；待真机验收后勾选）

当前版本是可运行的第一阶段骨架，尚不能视为完整功能等价版本；上面未完成项是发布 `v1.0.0` 前的硬性范围。

## 开发运行

```bash
bash scripts/build-release.sh                   # release 构建，自动重映射本机路径
cargo test                                     # 测试
cargo run --release                            # 本地启动托盘
cargo run --release -- --diagnose              # 不启动托盘，打印探测结果
bash scripts/package-macos-app.sh              # 打包 .app；不设 ASI_SIGN_IDENTITY 为 ad-hoc 签名
ASI_SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" bash scripts/package-macos-app.sh
ASI_SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" ASI_TEAM_ID="TEAMID" ASI_NOTARY_PROFILE="AC_API_KEY" bash scripts/notarize-macos-app.sh
```

最后一条执行签名 + 公证 + 装订，需要已配置 notarytool 凭据。

npm 发布优先使用 GitHub Actions Trusted Publishing（OIDC）：在 npmjs.com 的包设置（Settings → Trusted Publisher）授权 GitHub 仓库 `DuRunzhe/AgentIndicator` 的 `release.yml` workflow 执行 `npm publish` 后即可免去长期令牌（`package.json` 的 `repository.url` 必须指向本仓库，发布 job 通过 `id-token: write` 获取短期凭据）。尚未配置 Trusted Publisher 时，发布 job 会自动回退到仓库 Secret `NPM_TOKEN`（需有本包发布权限），保证标签发布不会漏掉 npm 包；配置好 Trusted Publisher 后不会再使用该 Secret，可将其删除。
