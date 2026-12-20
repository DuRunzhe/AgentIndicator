# 主图标调整：A1 状态灯形

最终选择：在 **A「横排信号舱」** 的基础上，把三盏灯换成应用内已有的状态灯形。

基线已同步：`main` = `origin/main` = `7d395d7`。本轮已把最终稿落入 `icons/` 与 `scripts/generate-icons.py`。

![A1 最终稿](A1-final-check.png)

## 最终方案

- 保留 A 的构图：824×824 圆角底、672×258 横舱、三盏等距灯；横向展开，不再让主体缩在竖条里。
- 灯形沿用托盘图标和菜单行的灯语言：
  - 琥珀 `#FFB000` — 等待确认：圆环 + 中心点
  - 蓝 `#007AFF` — 进行中：圆环 + 中心点
  - 绿 `#34C759` — 就绪：实心圆 + 对勾
- 不再使用泛化的三颗实心交通灯，也没有加入星芒、字母或倾斜。改动集中在灯形，A 的稳妥感保留。
- 主图标之外的行为不变：菜单栏动态状态灯、六态逻辑和应用内灯形均未改。

## 已落地的文件

- `icons/artwork-source.png` 换成 2048×2048 的方形 A1 源图。
- `scripts/generate-icons.py` 改为按方形源图直接缩放；同时修复了 Windows `.ico` 生成——旧文件实际只有一个 16×16 图标，现在 `16/24/32/48/64/128/256` 七个尺寸齐全。
- 重新生成 `icons/AgentStatusIndicator-1024.png`、`icons/AppIcon.icns`、`icons/AgentStatusIndicator.ico` 与 `icons/hicolor/` 下 8 个尺寸。
- `build.rs` 和 `scripts/install.sh` 中两处过时的“traffic-light”注释改成“status-light”。

## 过程记录

- `icon-concepts-board.png` 是最初四个方向的对照（当时推荐 B，最终由用户选定 A；对比结论以本页为准）。
- `size-check.png` 是最初四个方向的小尺寸验证。
- A1 的三个细化稿里：`A1-state-lamps` 被采用；`A2-agent-core`（蓝色灯中加入星芯）与 `A3-tilted-pod`（整舱轻微倾斜）只作比较，未采用。
- `A-horizontal-signal.svg/.png` 是未调整灯形前的 A 原稿。

## 源稿清单

- `A1-state-lamps.svg` — 最终稿矢量源
- `A1-final-check.svg/.png` — 最终稿说明板
- `A-horizontal-signal.svg/.png` — A 原稿
- `A2-agent-core.svg/.png`、`A3-tilted-pod.svg/.png` — 未采用的细化方向
- `icon-concepts-board.svg/.png`、`size-check.svg/.png` — 最初方案对照
- `B-agent-spark.*`、`C-agent-bubble.*`、`D-signal-a.*` — 最初其它三个方向
