# AgentStatusIndicator

**中文** | [English](README.en.md) | [变更日志](CHANGELOG.md) | [Changelog (EN)](CHANGELOG.en.md)

原生 AI Coding Agent 托盘监控器（macOS 优先，支持 Windows/Linux）。监控 Claude Code、Codex CLI、OpenCode、Gemini CLI、Grok CLI、Cursor（编辑器与 `cursor-agent` CLI）、DeepSeek Harness 与 Pi 等 Coding Agent 的运行状态：进程存活时按项目区分多个会话，在系统托盘汇总展示「等待确认、等待回复、进行中、就绪、异常、已停止」六态；可识别 error、failed、aborted 及断连信号，点击菜单项跳回对应终端或浏览器会话，并在需要人工介入时触发原生系统通知。

**DeepSeek Harness 桌面端**：桌面应用（Electron）用一个进程承载所有已打开的会话，因此托盘直接读取该进程所用 profile 的会话投影缓存，把每个活跃会话单独列成一行（标题、项目、模型、上下文占用）。投影缓存看不到的信号从会话事件日志补齐：**未决的确认提示**判为等待确认、**未回答的提问**（工具提问，或一轮结束时助手最后一句是问句）判为等待回复、**失败/断连**判为异常；`approval: never` 的会话识别为自动确认模式，不再重复提醒。等待确认、等待回复、异常的会话始终优先展示，超过 8 行时末尾以灰色「… N 个会话未显示」说明被省略的数量。点击任意一行会**直接切到那个会话**，并按本机实际能力逐级降级：① 原生会话路由 `dsh://session/<id>`（上游 shell 目前只认 `dsh://open`，因此这一级按版本号预判、默认未启用，行上的地址已经是这个形状，上游放行后改一个常量即生效）；② 借助 macOS **辅助功能**在应用侧栏里按下该会话所在的行，并用窗口标题确认切换成功；③ 只把窗口带到前台（`dsh://open`，可还原最小化窗口、重建被关闭的窗口）。第 2 级需要系统授权：这些设置与显示范围一起收在「设置 → DeepSeek Harness」分组里（会话显示范围为子菜单）。权限不给时，分组里那行变成「会话级跳转需要辅助功能授权，点击前往授权」（点它会先弹系统提示再定位到该面板）；授权后同一行变成「打开辅助功能设置」，随时可回到该面板。授权只在**用户主动要这个功能的那一刻**去要：启动托盘不弹任何提示，点击会话行也不会中途插一个确认框，只有打开「会话级跳转」开关（且当前仍未授权）或点击那行授权入口时才触发。且一次点击只出一个界面——macOS 的系统提示是唯一能把本应用写进辅助功能列表的手段，但每个签名只会弹一次，所以**首次**点击只弹系统提示（提示里那个「打开系统设置」按钮直达面板），**之后再点**则直接打开面板。未授权或找不到该会话时只退化为第 3 级。「会话级跳转」开关也在同一分组内，关掉即固定为第 3 级。显示范围**独立配置**：设置里有「ChatGPT / Cursor 会话显示范围」与「DeepSeek Harness」分组内的「会话显示范围」两组，各含 15 分钟 / 1 小时 / 12 小时 / 24 小时（默认）/ 全部；进行中、等待确认、等待回复、异常的会话始终保留。两者在**功能与数据层**各自独立：分别持久化为 `conversation_window` 与 `deepseek_desktop_window`，其中 `conversation_window` 同时送入 ChatGPT 托管会话与 Cursor 编辑器 Composer 会话，`deepseek_desktop_window` 送入 DeepSeek 桌面端会话，两组互不影响。托盘每一行都采用统一格式 `Kind (项目) · 标题`（标题未知时只保留 `Kind (项目)`，标题超过 24 字符截断）；DeepSeek Harness 的终端与桌面端会话不再区分形态——同一会话永远是一行，点击时按当前驱动方决定跳到 `dsh web` 还是桌面端窗口。

源码与发布：<https://github.com/DuRunzhe/AgentIndicator>

## 界面

### 托盘菜单

每行行首是六态状态灯，行文本与灯同色；列表下方是 Token 用量表与设置入口（CPU、内存两行默认关闭，可在“设置 → 显示配置”里打开）。

![托盘菜单（浅色外观）](docs/images/menu-light.png)

深色外观下是同一份菜单，只有行文本整体提亮，图标保持原色。

![托盘菜单（深色外观）](docs/images/menu-dark.png)

### 系统栏

菜单栏只占一个状态项：图标取当前最高优先级的状态，文字是该状态的会话计数，同一时刻只显示其中一种。

![系统栏在各状态下的样子](docs/images/menubar.png)

> 以上不是截图，而是按真实绘制逻辑渲染的示意图；图中项目名、会话标题与数字均为示例。

## 安装

当前已发布 **v0.2.50-alpha.6**：macOS arm64 为 Developer ID 签名 + 公证的应用包，x86_64 macOS、Windows 以及 Linux（x86_64 / ARM64 两种主流架构）的二进制与 npm 包由 [release workflow](.github/workflows/release.yml) 一并产出。

### curl（macOS / Linux）

```bash
curl -fsSL https://raw.githubusercontent.com/DuRunzhe/AgentIndicator/main/scripts/install.sh | sh
```

不带 `VERSION` 时脚本会依次从 GitHub API、releases 重定向与 npm registry 自动查找最新版本；只有三者都不可达时才需要手动指定。更新：重新运行上面的安装命令即可（默认取最新版本）。macOS（Apple Silicon）下除命令行二进制外，脚本还会一并从 Release 下载公证的 `.app` 装进“应用程序”（该 `.app` 资产随 workflow 改动后的新版本发布；若某版本未发布此资产，脚本会打印提示并仅安装命令行二进制）。

指定版本：

```bash
curl -fsSL https://raw.githubusercontent.com/DuRunzhe/AgentIndicator/main/scripts/install.sh | VERSION=0.2.50-alpha.6 sh
```

指定安装目录：

```bash
curl -fsSL https://raw.githubusercontent.com/DuRunzhe/AgentIndicator/main/scripts/install.sh | PREFIX=/usr/local/bin sh
```

#### 添加到系统应用（可选）

- **macOS（Apple Silicon）**：无需手动处理。安装脚本会自动下载公证的 `.app` 并装入 `/Applications`（不可写时回退 `~/Applications`），之后可从启动台（Launchpad）或 `open -a AgentStatusIndicator` 启动，不会被 Gatekeeper 拦截；命令行二进制则装入 `${PREFIX:-$HOME/.local}/bin`。
- **macOS（x86_64）**：该架构目前未随 Release 发布公证 `.app`，此方式只安装命令行二进制；需要应用包请改用 npm / Bun 渠道。
- **Linux**：无需手动处理。安装脚本按 `uname -m` 选择产物，x86_64 与 ARM64（aarch64）均有官方二进制；脚本还会自动写入桌面入口 `$XDG_DATA_HOME`（默认 `~/.local/share`）下的 `applications/agent-status-indicator.desktop` 与 `icons/hicolor/…` 图标；桌面环境支持 AppIndicator/StatusNotifier 即可从应用列表启动。

### npm（跨平台）

```bash
npm install -g agent-status-indicator
```

装完即可用 `agent-status-indicator` 命令启动托盘。npm 包内置各平台预编译二进制，不需要 Rust 或 Node 原生工具链；macOS（Apple Silicon）包内含已公证的 `.app`，不会被 Gatekeeper 拦截。

更新到最新版：

```bash
npm update -g agent-status-indicator
```

#### 添加到系统应用（可选）

**macOS（Apple Silicon）**：把包内公证的 `.app` 复制进“应用程序”。

```bash
cp -R "$(npm root -g)/agent-status-indicator/app/darwin-arm64/AgentStatusIndicator.app" /Applications/
```

之后可用 `open -a AgentStatusIndicator` 或启动台启动。
更新时如需替换 /Applications 里的旧副本，先删除旧 `.app` 再重新复制。

**Windows**：给“开始菜单”创建快捷方式（在 PowerShell 中执行）。

```powershell
$exe = "$(npm root -g)\agent-status-indicator\bin\win32-x64\agent-status-indicator.exe"
$ws = New-Object -ComObject WScript.Shell
$lnk = $ws.CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\AgentStatusIndicator.lnk")
$lnk.TargetPath = $exe
$lnk.Save()
```

**Linux**：写入桌面入口（桌面环境需支持 AppIndicator/StatusNotifier）。目录名按架构区分：x86_64 为 `linux-x64`，ARM64（aarch64）为 `linux-arm64`。

```bash
# ARM64 机器请把 linux-x64 换成 linux-arm64
BIN="$(npm root -g)/agent-status-indicator/bin/linux-x64/agent-status-indicator"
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

### Bun（跨平台）

Bun 直接读取 npm registry，全局目录默认在 `$(bun pm root -g)`，命令入口在 `~/.bun/bin`：

```bash
bun install -g agent-status-indicator
```

更新到最新版：

```bash
bun update -g agent-status-indicator
```

#### 添加到系统应用（可选）

**macOS（Apple Silicon）**：

```bash
cp -R "$(bun pm root -g)/agent-status-indicator/app/darwin-arm64/AgentStatusIndicator.app" /Applications/
```

**Windows**（PowerShell）：

```powershell
$exe = "$(bun pm root -g)\agent-status-indicator\bin\win32-x64\agent-status-indicator.exe"
$ws = New-Object -ComObject WScript.Shell
$lnk = $ws.CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\AgentStatusIndicator.lnk")
$lnk.TargetPath = $exe
$lnk.Save()
```

**Linux**：

```bash
# ARM64 机器请把 linux-x64 换成 linux-arm64
BIN="$(bun pm root -g)/agent-status-indicator/bin/linux-x64/agent-status-indicator"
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

### Homebrew（macOS / Linux）

本项目同时支持 Homebrew on Linux（x86_64 与 ARM64）。macOS 与 Linux 各自按架构取对应的 Release 产物；Linux 下公式会自动安装 `libayatana-appindicator`（带 GTK3 依赖），因为托盘后端在运行时加载该库。Linux 产物基于 Ubuntu 24.04 构建，需要 glibc 2.39+（Ubuntu 24.04+、Debian 13+ 等）。

本项目的 Homebrew tap 就是源码仓库本身，`Formula/agent-status-indicator.rb` 随版本一起提交在这里。Homebrew 7 起第三方 tap 必须先信任一次才能加载其中的公式（记录在 `~/.homebrew/trust.json`，可用 `brew untrust DuRunzhe/agentindicator` 撤销），所以第一次安装要先把本仓库注册为 tap 并信任：

```bash
brew tap DuRunzhe/agentindicator https://github.com/DuRunzhe/AgentIndicator
brew trust DuRunzhe/agentindicator
brew install DuRunzhe/agentindicator/agent-status-indicator
```

更新到最新版（`brew update` 会拉取本仓库里的公式）：

```bash
brew update && brew upgrade DuRunzhe/agentindicator/agent-status-indicator
```

早先的独立 tap `DuRunzhe/tap` 已在 GitHub 归档（archived），固定在其最后一个版本、不再更新；它仍可 clone，所以老的 `brew tap` 不会立刻报错。从它迁移：

```bash
brew uninstall DuRunzhe/tap/agent-status-indicator
brew untap DuRunzhe/tap
```

然后按上面三行安装。

#### 添加到系统应用（可选）

Homebrew tap 只安装**命令行二进制**（真实位置 `$(brew --prefix)/opt/agent-status-indicator/bin/agent-status-indicator`，`$(brew --prefix)/bin/agent-status-indicator` 是指向它的符号链接），**不含 macOS `.app`**，所以没有可复制进 `/Applications` 的应用包。

- 只需托盘与开机自启：直接运行 `agent-status-indicator`，在“设置”菜单打开「开机自启」，或注册为 brew 服务：

  ```bash
  brew services start agent-status-indicator
  ```

- 确实需要在 Launchpad / Spotlight 中出现的 `.app`：请改用 npm 或 Bun 方式安装（内含公证的 `.app`），Homebrew 方式卸载即可，不必两种都装。

**Linux**：brew 安装不写桌面入口。请在桌面会话内直接运行 `agent-status-indicator`，或用应用“设置”里的「开机自启」（XDG autostart）。鼠标托盘图标需要桌面环境提供 AppIndicator/StatusNotifier 支持（GNOME 需安装 AppIndicator 扩展）；`brew services` 不推荐用于 Linux，systemd user unit 不会继承桌面会话的显示变量。

### PowerShell（Windows）

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://raw.githubusercontent.com/DuRunzhe/AgentIndicator/main/scripts/install.ps1 | iex"
```

更新：重新运行上面的安装命令即可（默认取最新）。

#### 添加到系统应用（可选）

脚本把可执行文件放在 `%LOCALAPPDATA%\Programs\AgentStatusIndicator\agent-status-indicator.exe` 并把该目录加入用户 PATH，但**不会**自动创建开始菜单快捷方式。需要时在 PowerShell 中执行：

```powershell
$exe = "$env:LOCALAPPDATA\Programs\AgentStatusIndicator\agent-status-indicator.exe"
$ws = New-Object -ComObject WScript.Shell
$lnk = $ws.CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\AgentStatusIndicator.lnk")
$lnk.TargetPath = $exe
$lnk.Save()
```

开机自启可在应用“设置”菜单中开启。

### winget（Windows，合入 microsoft/winget-pkgs 后可用）

```powershell
winget install --id DuRunzhe.AgentStatusIndicator
```

更新到最新版：

```powershell
winget upgrade --id DuRunzhe.AgentStatusIndicator
```

合入后由 winget 自行管理文件位置，并自动注册开始菜单入口，无需手动「添加到系统应用」。

### GitHub Release

直接下载 https://github.com/DuRunzhe/AgentIndicator/releases 下对应平台的 `tar.gz` / `zip`，以及 npm `tgz`。安装脚本会校验随资产发布的 `.sha256`。

注意：`tar.gz` / `zip` 资产默认只含命令行二进制；公证 `.app` 单独以 darwin-arm64 的 `*.app.tar.gz` 发布（npm `tgz` 内也含一份），macOS Apple Silicon 用上方 curl 命令安装时会自动装好。手动解压的二进制需自己决定放在哪、是否创建开始菜单 / desktop entry。

### 使用

```bash
agent-status-indicator
agent-status-indicator --version
agent-status-indicator --help
agent-status-indicator --diagnose
agent-status-indicator --diagnose-deepseek-desktop
agent-status-indicator --diagnose-usage
agent-status-indicator --debug-ui
agent-status-indicator --check-update
```

- `--version` / `-V`：打印版本（如 `agent-status-indicator 0.2.50-alpha.6`），不启动托盘。
- `--help` / `-h`：打印全部可用参数，不启动托盘；不认识的参数会被直接拒绝并以退出码 2 结束，不会静默走到启动托盘（那条路径在没有 app bundle 时会在 AppKit 内崩溃）。
- `--diagnose`：打印当前探测到的 Agent、会话与状态，不启动托盘。
- `--diagnose-deepseek-desktop`：只诊断 DeepSeek Harness 桌面端：识别到的宿主进程、所用 `DSH_HOME`、读到的会话，以及一次会话缓存扫描（冷读/稳态）的耗时，不启动托盘。
- `--diagnose-usage`：打印当前维度的 Token 用量（加 `--usage-period week|month` 换维度，加 `--render` 输出与菜单完全一致的表格），不启动托盘。
- `--debug-ui`：调试模式，把托盘 UI 状态写入 `~/.agent-status-indicator-ui.json`。
- `--check-update`：向 GitHub 查询最新版本并打印结果，不启动托盘。
- 单击托盘图标展开菜单：每行以统一格式 `Kind (项目) · 标题` 显示会话（Claude、Codex、ChatGPT、OpenCode、DeepSeek Harness、Pi、Gemini、Grok、Cursor 均如此，标题缺失时只保留 `Kind (项目)`），并按“等待确认 → 等待回复 → 进行中 → 就绪”排序，附带模型、上下文、时长与 CPU/内存占用（`· CPU 12.5% · 内存 300M`，每个数值都带标签，不会被读成下方的 Token 计数）；点击存活实例可跳回对应终端、浏览器会话或把 DeepSeek Harness 桌面端窗口带到前台。每行行首是状态灯：等待确认为琥珀色圆环加中心点，等待回复为更醒目的橙色圆环加中心点，进行中为蓝色圆环加中心点，就绪为绿色实心圆加对勾，已停止为灰色实心圆，异常为红色实心圆加感叹号；行文本与该灯同色，浅色菜单下加深、深色菜单下提亮，两种外观都保持在 4.5:1 以上。等待回复的文字比常规加深色再亮一档，确保它比就绪的绿色更先被看到。菜单栏图标复用同一套灯，忙碌时只有中心点按两秒一拍呼吸，尺寸与颜色不变；会话列表为空时显示的是一枚空心灰环。
- 系统通知默认关闭，可在“设置”中开启，并调整等待确认、等待回复、任务完成及自动确认模式下的通知；“任务完成”是「进行中」切换到「就绪」那一刻的一次性通知，不参与 0/60/180 秒的等待提醒。
- 会话列表下方是**资源与用量表**：每行一个指标（`CPU`、`内存`、`输入`、`命中`、`输出`、`费用`），列从左到右依次是行名、**总计**、以及 Claude / Codex / OpenCode / DeepSeek / Pi / Gemini / Grok / Cursor 各一列。总计紧跟行名，先读到汇总；表头与 `--` 占位用更淡的灰色，总计列加粗并使用等宽数字，数字逐位对齐。资源行（CPU、内存）是该 Agent **整棵进程树**的实时值（macOS 从已有的 `ps` 采样读取 `pcpu`/`rss`，Windows/Linux 复用已刷新的 `sysinfo` 快照），用量行（输入、命中、输出、费用）来自所选周期的会话记录，表头上方一行 `当日 / 昨日 / 最近七天 / 当周 / 当月 ▾` 切换周期（一级菜单中的周期标题在当前选项右侧固定显示本地日期区间，如 `最近七天  2026-12-12 – 2026-12-18`）。`命中` 是输入中缓存命中的比例，一个百分比而不是把两个数塞进一格。宿主的多个会话（ChatGPT、Cursor 编辑器与 DeepSeek Harness 桌面端）按进程去重，不会重复累加，Codex 与 ChatGPT 合并为「Codex」一列；这类宿主行以及各 DeepSeek 会话行的 CPU 与内存只出现在汇总里。未运行的 Agent 仍占一列并显示 `--`，因此列数不会随会话变化而跳动。CPU、内存与 Token 用量各自有独立的显示开关，关掉某一行后其余行共用同一套列宽。首次启动（或配置里还没有这两个键）时 CPU 与内存默认关闭，表格只显示 Token 用量行；一个开关管同一个数字的两处出现——关掉「CPU 占用」后表格里的 CPU 行和会话行尾部的 CPU 数值一起消失，关掉「内存占用」同理。同一个数字在两处出现，但两处的文字不会混：会话行尾部是 `· CPU 12.5% · 内存 300M`，带标签，不会被读成下方的 Token 计数。
- “设置”提供九项显示选项（时长、模型、上下文占比/已用/总量、CPU、内存、Token 用量、已停止 Agent）、语言、开机自启、DeepSeek 浏览器标签页复用，以及 DeepSeek Harness 分组（会话显示范围子菜单、**会话级跳转**开关；未授权且开关打开时再加一行可点击的授权入口，授权后自动消失）。CPU 与内存按会话的**整棵进程树**汇总（macOS 从已有的 `ps` 采样读取 `pcpu`/`rss`，Windows/Linux 复用已刷新的 `sysinfo` 快照），无额外进程拉起；ChatGPT、Cursor 编辑器与 DeepSeek Harness 桌面端这类**一个进程承载多个会话**的宿主行，其数值为宿主级、无法拆分到单个会话；DeepSeek 的各个会话条目以及这类宿主行都不再显示 CPU 与内存，数值只在汇总中出现。会话显示范围按来源**分成两组独立配置**：「ChatGPT / Cursor 会话显示范围」与「DeepSeek Harness → 会话显示范围」，各自支持 15 分钟、1 小时、12 小时、24 小时（默认）或全部；进行中、等待确认/回复或异常的会话始终保留。二者分别持久化、分别作用，改变其中一组不影响另一组。
- 点击“设置”中的 Claude 上下文采集菜单项可安装或卸载采集器。安装会配置 Claude 的 `statusLine`，保留并转发原有命令；卸载会还原原配置。
- “关于”面板带系统标题栏，自上而下依次是图标、名称、版本、一句话产品介绍、更新按钮、“更新到 Alpha 版”链接、「项目主页 / 问题反馈 / 版本发布」三个链接、版权，最底部是居中的“关闭”按钮。面板每次打开都会检查 GitHub 最新版本，有新版本时按钮变为“更新到 x.y.z”，点击后显示进度并在下载完成后自动安装、重启。Alpha 链接把检查切到 alpha 通道（含预发布版本），没有快捷键，不会抢正式版更新按钮的位置。四行链接同样使用系统链接色、不带下划线，间距与按钮统一落在 4px 网格上。
- 已按上文加入系统应用后，也可以直接从图形启动器启动。

## 卸载

各渠道独立安装，请按实际使用的渠道分别卸载。

Homebrew：

```bash
brew uninstall DuRunzhe/agentindicator/agent-status-indicator
```

若之前运行过 `brew services start`，先停止服务：

```bash
brew services stop agent-status-indicator
```

npm：

```bash
npm uninstall -g agent-status-indicator
```

Bun：

```bash
bun remove -g agent-status-indicator
```

curl 安装的二进制：

```bash
rm -f ~/.local/bin/agent-status-indicator
```

若安装时用了 `PREFIX`，删除对应目录里的该文件。winget 合入后：

```powershell
winget uninstall --id DuRunzhe.AgentStatusIndicator
```

应用内开启的开机自启会留下 LaunchAgent，卸载后手动清理：

```bash
launchctl bootout "gui/$(id -u)/com.agentstatusindicator.app" 2>/dev/null || true
rm -f ~/Library/LaunchAgents/com.agentstatusindicator.app.plist
```

配置文件按系统存放：macOS 为 `~/Library/Application Support/agent-status-indicator/config.json`，Linux 为 `${XDG_CONFIG_HOME:-$HOME/.config}/agent-status-indicator/config.json`，Windows 为 `%APPDATA%\agent-status-indicator\config.json`。可按需删除；会话文件无需清理。
## 实现方案

核心采用 **Rust 单进程 + `tray-icon` 原生系统托盘**。直接运行二进制或 `.app` 无需 Node.js；通过 npm / Bun 命令启动时会额外常驻一个 Node 包装进程。

选择这套方案的原因：托盘本来就是轻量原生控件，使用 WebView 会额外引入渲染进程和几十到上百 MB 内存；纯 Swift 又无法共享 Windows/Linux 实现。Rust 可同时满足原生菜单、单二进制发布和低常驻资源占用。

### 架构

```text
系统进程表 ───────┐
Claude session ───┤
Codex rollout ────┤
Gemini session ───┤
Grok session ─────┼─> 2 秒增量采集器 ─> 状态优先级引擎 ─> 原生托盘菜单
Cursor state DB ──┤                              ├─> 原生系统通知
OpenCode SQLite ──┤                              └─> 终端/浏览器/桌面端聚焦
DeepSeek 进程 ────┤
DeepSeek 桌面缓存 ┘
```

状态优先级：等待确认 → 等待回复 → 进行中 → 就绪 → 已停止。工具调用必须按 ID 配对，只有未完成的 `request_user_input` / `AskUserQuestion` 判为等待回复，显式提权或完整终端确认提示判为等待确认。

DeepSeek Harness 终端会话与桌面端走两条路径：终端 `dsh` 进程按项目读取 `~/.dsh/sessions` 日志；桌面应用（Electron，`DeepSeek Harness.app`）由一个进程承载全部会话，托盘改为读取该进程 `DSH_HOME` 下 `storages/session_projcache/sessions` 的每会话投影缓存——未完成的 `openStep`/`pendingCalls` 判为进行中，投影里的 `userQuestions.active`、日志里未回答的 `ask_user_question`，或一轮最后一条助手消息以问号结尾，判为等待回复；其余为就绪。每条会话一行，`open_url` 为空时点击回到桌面端窗口。

Gemini CLI、Grok CLI 与 Cursor CLI 共用同一套**按项目绑定会话**的规则：同一项目里多个进程各自绑定自己的会话文件，避免互相镜像；工具调用按 ID 配对，未完成判为进行中。Gemini 的会话记录会写出 `awaiting_approval`，因此等待确认可直接读取；Grok 的 `updates.jsonl` 用 `pending_interaction` 表示等待、`turn_completed` 表示一轮结束（失败时带 `error_kind`）；Cursor CLI（`cursor-agent`，安装器也会链接 `agent`）的 `store.db` 没有错误与审批字段，因此这两态不从 CLI 会话记录判定，只由工具配对与进程活跃度给出状态。Gemini 与 Grok 的“进行中”还带**无写入回退**：Gemini 5 分钟、Grok 1 分钟没有任何新记录时，状态交回进程活跃度判断，避免被中断的轮次因最后一条工具状态没写回而永久停在“进行中”。

Cursor 编辑器侧走另一条路径：读取 `globalStorage/state.vscdb` 里的 `composerData:<id>` 与 `bubbleId:<id>:*`。`composerData` 的 `status`、`generatingBubbleIds`、`modelConfig`、`contextTokensUsed`/`contextTokenLimit` 和 `bubbleId` 的文本、工具状态、`tokenCount` 一起给出状态、标题、模型、上下文与用量；`workspaceStorage/*/workspace.json` 把 Composer 归到项目，工作区头部的 `hasBlockingPendingActions` 判为等待确认。编辑器用一个 Electron 进程承载全部 Composer，因此每条会话行共享宿主的 CPU/内存；已结束的 Composer 与 ChatGPT 托管会话共用「ChatGPT / Cursor 会话显示范围」。

**判定规则何以保持通用**（避免硬编码式探测）：

- 投影缓存拿不到的信号（等待、失败）从会话事件日志推导：事件类型先归类为**语义角色**（turn 开/关、进展、失败、审批、提问、无关、未知）一张表，再交给一个**按事件序号排序的时间线状态机**，而不是把事件名直接写进判定分支。
- 失败被建模为**日志中的一个位置**而非锁存标志：`llm/retry` 的 `retry >= maxRetries` 记为失败，之后只有出现"对话确实往前走了"的事件才视为已恢复。`step/end`/`turn/end` 有意不算进展——失败的轮次会自己关闭，离线会话正是停在这里。两者都是**从字段语义推导**（`retry`/`maxRetries` 来自插件自身的重试预算），不是魔法数字。
- 会话日志里没有 error 事件：`agent/error` 是总线事件、不落盘（见官方 API 目录），因此失败必须由 `llm/retry` 推导。
- **未知事件被计数而非静默忽略**：事件类型表对照 `dsh-session` 的官方清单（59 类）逐项覆盖，`--diagnose-deepseek-desktop` 会输出每个会话的 `unknownEvents`；上游新增事件类型时会显示为非零数字，而不是变成一次静默误判。
- **格式变动可见**：解析容错（不因一份坏文档让托盘失效），但每一次偏离预期形状都被计数成"格式健康度"：投影版本不符、结构改名、JSON 不可读、重试预算字段缺失、profile 目录不存在。健康度不达标时菜单里会出现一行灰色告警（如「DeepSeek Harness 设定档格式已变更 (N)」），而不是安静地少几个会话——这正是"空列表"和"应用空闲"无法区分的问题。`scripts/verify-format-mutations.sh` 用 6 种上游格式变异验证这套机制。
- 终端与桌面两条读取器**共用同一份**事件分类与时间线实现，不各自维护一套规则。

### Token 用量表

托盘在会话列表下方展示一张资源与用量表：表头上方一行 `当日 / 昨日 / 最近七天 / 当周 / 当月 ▾` 切换周期（一级菜单中的周期标题在当前选项右侧固定显示本地日期区间，如 `最近七天  2026-12-12 – 2026-12-18`），行是 `CPU`、`内存`、`输入`、`命中`、`输出`、`费用`，列是行名、**总计**和 Claude / Codex / OpenCode / DeepSeek / Pi / Gemini / Grok / Cursor。用量表**按需加载**：只有托盘图标的悬停或点击（打开菜单的意图）、切换周期、重新开启「Token 用量」或选择「刷新」时才重算；菜单关闭后不后台轮询，启动时也不加载用量数字和价目表，价格表与汇率的刷新只在一次实际重算之后触发。（Linux 的 AppIndicator 没有托盘悬停/点击事件，启动时加载一次初始快照，之后由菜单操作触发更新。）用量数字仍从各 Agent 自己的会话记录推导，**不额外写入任何用量账本**（只缓存一份 models.dev 公开价目表，见下）；进程内只缓存"已解析文件的按本地日分桶结果"，以 mtime + 文件长度失效（DeepSeek 事件日志另外记住已消费的压缩偏移，只解压新增的 zstd 帧），稳态一轮约 2 ms。扫描进行中不在周期标题上放转动字符：表格下方说明行显示一条弱提示“正在加载用量…”（有旧快照时为“正在更新用量… 当前为上次结果”）；Token 与费用行仍保留旧数值，但整块降为次级文字色（非 macOS 菜单在首列加“…”），CPU/内存行保持正常样式。

| Agent | 数据来源 | 周期归属 |
|---|---|---|
| Codex | rollout 的 `token_count`（线程累计值取差） | 事件时间戳 |
| Claude Code | transcript 每条 assistant 的 `usage`（按 `message.id` 去重） | 记录时间戳 |
| Pi | session JSONL 每条 assistant 的 `usage` / `cost`（按 `responseId` 去重） | 记录时间戳 |
| OpenCode | `opencode.db` 的 `message` 表一条聚合 SQL（含真实 `cost`） | `time_created` |
| DeepSeek Harness | 事件日志 `~/.dsh/sessions/*/session-*/session.v4.jsonl.zstd` 的每条 `assistant/message.usage`（模型取 `data.message.source.model`），按完整 zstd 帧增量读取：记住已消费的压缩偏移、文件身份/前 8 字节锚点与已计 `seq`，只解压新增帧，截断或改写则从头重读；没有事件日志时回退投影缓存 `rows.tokenUsage.totals` | 事件时间戳 |
| Gemini CLI | session JSON 的每条 `gemini` 消息：`input` + `tool` 计输入，`cached` 为其中的缓存读，`output` + `thoughts` 计输出（`model` 用于费用估算） | 记录时间戳 |
| Grok CLI | `updates.jsonl` 的 `turn_completed.usage`（按 `prompt_id` 去重，`costUsdTicks` 换算金额） | 事件时间戳 |
| Cursor 编辑器 | `state.vscdb` 的 `bubbleId:*` 每条消息 `tokenCount`（input/output；无缓存与费用字段；模型取气泡或 composer 的 modelName） | 消息 `createdAt` |
| Cursor CLI | `store.db` 不记录 token 用量，因此 CLI 不向该列贡献；CPU/内存仍正常汇总 | — |

口径统一为：`输入` 含缓存读/写，`命中` 是其中的缓存读所占的百分比（输入为 0 时留空；Cursor 只记录输入/输出、没有缓存分项，命中显示 `--` 且不计入总计命中率）；`输出` 含推理 token，输出 token 不存在缓存命中，缓存只作用于输入侧。没有数据的单元格一律显示 `--`。

费用口径：本地记录自带 `cost` 且金额为正时直接采用（OpenCode、Pi、Grok；Pi 认不出模型时会写 `cost.total=0`，这个 0 不算记录价，仍交给 models.dev 估算，除非 `totalFromProvider` 为真表示供应商确实免费）；没有 `cost` 的记录按模型和四类 token 分项（未缓存输入、缓存读、缓存写、输出）乘以 [models.dev](https://models.dev) 的公开单价估算。估算金额前加 `≈`，没有 `≈` 的是本地记录金额；表格下方另有一行注明价目来源与拉取日期。价目表从 `https://models.dev/api.json` 每日刷新，缓存到系统缓存目录的 `agent-status-indicator/models-dev-prices.json`，不写入用量账本；刷新失败时继续用上一份缓存。匹配模型时优先该 Agent 对应的 provider（如 Claude Code → anthropic、Codex → openai），其次按模型家族或 canonical provider。估算按基础 token 单价计算，不含阶梯/上下文加价、时段折扣、搜索等账单费用，也不是官方账号账单；匹配不到模型或价格的部分不计入估算，整格保持 `--`。`--diagnose-usage [--usage-period week|month] [--render]` 可打印与本表完全一致的内容，便于与各 Agent 自带的 `/stats` 对数。

币种跟随菜单语言：英文 = 美元 `$`，简体中文 = 人民币 `¥`，繁体中文 = 新台币 `NT$`，日文 = 日元 `¥`，韩文 = 韩元 `₩`，印尼文 = 印尼盾 `Rp`，马来文 = 马币 `RM`，越南文 = 越南盾 `₫`，西班牙文/法文/意大利文/德文 = 欧元 `€`，俄文 = 卢布 `₽`，土耳其文 = 里拉 `₺`；符号位置（前置/后置）、小数位（日元、韩元、印尼盾、越南盾不带小数）与千分位也按该语言的写法。换算用美元基准汇率表，从 `https://open.er-api.com/v6/latest/USD` 每日刷新一次，缓存到同一缓存目录的 `agent-status-indicator/fx-rates.json`；刷新失败沿用上一份，完全没有时整格回落到 `US$`（英文仍是 `$`）——也就是记录本身的单位，不会拿猜出来的数字冒充折算值。表下方那行会追加换算币种与汇率日期。价目与估算仍以 models.dev 的美元单价为准，换算用的是公开汇率而非账单汇率，所以折算后的数字只用于快速读数。

### 依赖

| 依赖 | 用途 | 常驻额外进程 |
|---|---|---:|
| Rust 标准库 + `crossbeam-channel` | 采集/UI 解耦 | 0 |
| `tray-icon` + `winit` | macOS/Windows/Linux 原生托盘与事件循环 | 0 |
| `sysinfo` | 一次刷新进程树 | 0 |
| `serde_json` | 增量解析 JSON/JSONL | 0 |
| `zstd` | 内置流式解压 DeepSeek 事件日志的 zstd 帧 | 0 |
| `objc2-user-notifications` | macOS `UNUserNotificationCenter` 原生通知与点击回调 | 0 |
| `windows` | Windows WinRT Toast 通知与前台激活回调 | 0 |
| `notify-rust`（zbus 后端） | Linux Freedesktop D-Bus 通知与“打开会话”动作 | 0 |

Linux 运行时需桌面环境提供 AppIndicator/StatusNotifier 支持（GNOME 需安装 AppIndicator 扩展）；官方 Linux 产物基于 Ubuntu 24.04 构建，x86_64 与 ARM64 共用同一 glibc 基线（2.39+，适用于 Ubuntu 24.04+、Debian 13+ 等当前主流发行版）。Windows 使用系统通知区域；macOS 使用 NSStatusItem。

## 性能验收指标

指标以 release 构建、10 个活跃 Agent、累计 1 GB 会话日志为压力场景：

| 指标 | 目标 | 说明 |
|---|---:|---|
| 稳态 RSS（macOS） | ≤ 35 MB | 单二进制、无常驻解释器与渲染进程的开销下限 |
| 空闲平均 CPU | ≤ 0.5% | 2 秒采集，无每秒进程拉起 |
| P95 状态发现延迟 | ≤ 2.5 秒 | 当前约 2 秒轮询 |
| 托盘菜单打开 P95 | ≤ 50 ms | UI 不等待采集与磁盘读取 |
| 稳态磁盘写入 | 0 B/s | 状态保存在内存；仅配置与每天一次的公开价目缓存落盘 |
| 长日志每轮读取 | 仅新增字节 | DeepSeek 事件日志按已消费压缩偏移 + 文件身份/锚点增量解码，只解压新增 zstd 帧 |
| 桌面端会话扫描 | ≤ 3 ms | 未变化时只 stat；实测 0.03–0.10 ms，无文件变化时 0 次解析 |
| 桌面端单会话变化 | ≤ 15 ms | 投影缓存整篇重写，单篇 2–25 KB，实测约 11 ms 解析 |
| 安装体积 | ≤ 15 MB（压缩后） | 单个 strip + LTO 二进制 |

CI 应在 macOS arm64/x64、Windows x64、Linux x64/ARM64 上记录 RSS、CPU、扫描耗时和菜单更新时间；超过预算即阻止发布。

## 当前实现进度

- [x] 单进程原生系统托盘
- [x] Claude/Codex/OpenCode/Gemini/Grok/Cursor/DeepSeek 多实例进程发现
- [x] 进程树任务活跃判定、2 秒异步刷新、六态数据模型（含异常）
- [x] Gemini CLI：按 `projects.json` 定位 `~/.gemini/tmp/<项目>/chats`，兼容整篇 JSON 与追加式 JSONL，读取工具审批、模型、上下文与用量
- [x] Grok CLI：按 `$GROK_HOME/sessions/<编码项目>/<会话>` 绑定会话，从 `updates.jsonl` 的 `turn_completed`/`pending_interaction` 判定状态，读取标题、模型、上下文与用量
- [x] Cursor CLI（`cursor-agent`）：读取 `~/.cursor/chats/<工作区>/<会话>/store.db`，按工具调用配对结果判定状态，读取标题与模型（该格式不记录 token 用量）
- [x] Cursor 编辑器：读取全局 Composer 数据库 `state.vscdb` 的 `composerData`/`bubbleId`，按 `status`/`generatingBubbleIds`/工具状态判定状态，读取标题、项目、模型、上下文与 bubble 用量，并复用「ChatGPT / Cursor 会话显示范围」
- [x] DeepSeek projection/session 状态、等待信号、模型与上下文解析
- [x] DeepSeek Harness 桌面端：宿主进程识别、按会话投影缓存读取多会话状态、会话事件日志补齐等待确认与异常、自动确认模式识别、按会话显示范围过滤、溢出计数行
- [x] DeepSeek Harness 桌面端会话级跳转，按能力逐级降级：原生 `dsh://session/<id>`（按版本号预判，行上的地址已是该形状）→ macOS 辅助功能按下侧栏会话行并用窗口标题校验 → 仅 `dsh://open` 聚焦窗口；设置内含开关与辅助功能授权入口
- [ ] DeepSeek Harness 原生会话路由（依赖上游：shell 只处理 `dsh://open`；放行后把 `NATIVE_ROUTE_MIN_VERSION` 设为该版本即可）
- [x] Codex Terminal 确认界面与后台任务正向状态纠正
- [x] 原生动态菜单、汇总图标、npm/Homebrew 发布骨架
- [x] 六态状态灯：菜单栏图标、会话行与空列表共用一套绘制与调色板，行文本与灯同色
- [x] 逐字节增量解析 Claude/Codex transcript，工具 ID 配对、模型与上下文
- [x] OpenCode SQLite 状态、模型和上下文读取
- [x] 等待态原生通知与 0/60/180 秒提醒；点击通知聚焦对应终端或 DeepSeek 浏览器会话
- [x] 任务完成通知：会话从「进行中」变为「就绪」时一次性提醒，可在“设置 → 通知”中单独开关
- [x] macOS 按 TTY 精确定位 Terminal/iTerm 标签页
- [x] 原生设置菜单、九项显示配置（含 CPU、内存各自独立开关、按 Agent 的资源与用量表）和 macOS 登录启动设置
- [x] macOS LaunchAgent、Windows Startup、Linux XDG autostart 登录启动
- [ ] Windows/Linux 对既有终端窗口的精确聚焦（实现已合入：Windows 直接走 Win32 还原并置前所属终端窗口，Linux 沿进程树定位终端模拟器窗口；待真机验收后勾选）

当前版本是可运行的第一阶段骨架，尚不能视为完整功能等价版本；上面未完成项是发布 `v1.0.0` 前的硬性范围。

## 开发运行

release 构建（自动重映射本机路径）：

```bash
bash scripts/build-release.sh
```

运行测试：

```bash
cargo test
```

本地启动托盘：

```bash
cargo run --release
```

不启动托盘，打印当前探测到的 Agent、会话与状态：

```bash
cargo run --release -- --diagnose
```

macOS 打包 `.app`。不设 `ASI_SIGN_IDENTITY` 时做 ad-hoc 签名，设置后用 Developer ID 签名：

```bash
bash scripts/package-macos-app.sh
ASI_SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" bash scripts/package-macos-app.sh
```

签名 + 公证 + 装订（需要已配置 notarytool 凭据）：

```bash
ASI_SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" ASI_TEAM_ID="TEAMID" ASI_NOTARY_PROFILE="AC_API_KEY" bash scripts/notarize-macos-app.sh
```

npm 发布使用 GitHub Actions 的 Trusted Publishing（OIDC），不再读取 `NPM_TOKEN`。npmjs.com 的包设置（Settings → Trusted Publisher）需授权 GitHub 仓库 `DuRunzhe/AgentIndicator` 的 `release.yml` workflow 执行 `npm publish`；`package.json` 的 `repository.url` 必须指向本仓库，发布 job 通过 `id-token: write` 获取短期凭据。
