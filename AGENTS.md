# AGENTS.md

Windows 专用 Rust 桌面应用（eframe/egui）：为 llama.cpp 的 llama-server.exe 提供图形前端（硬件检测、模型推荐、内置聊天）。UI 与注释为中文。无测试、无 CI——验证手段就是构建和运行。

## 命令

- `cargo build --release` → 产物 `target\release\llmcpp-gui.exe`。build.rs 用 winres 把 `assets/icon.ico` 嵌入为资源 ID 1（改动 icon 会触发重编译）。
- `cargo run -- --print-hardware` — 无 GUI 诊断模式：打印硬件检测结果与模型推荐后退出。验证 `hardware.rs`/`models.rs` 改动用它，不用开 GUI。
- 仓库没有任何 `#[test]`。回归验证 = 构建零警告 + `--print-hardware` 输出正常。

## 陷阱

- **编辑源码用 UTF-8**：曾因编辑器/重定向问题在 `main.rs` 字符串字面量里混入过 NUL 字节，导致 git 把文件当二进制（已修复）。若 diff 再显示 "Binary files differ"，先查 NUL/编码；PowerShell 的 `>` 重定向默认输出 UTF-16，别用它生成源码或临时副本。
- **Rust edition 2024**：`unsafe fn` 内部再调用 unsafe 函数必须显式包 `unsafe { ... }`（`unsafe_op_in_unsafe_fn` 默认 warn），否则构建出一堆 E0133 警告。
- **windows crate 0.101**：Win32 API 返回 `Result`/`BOOL`，必须 `.unwrap()` / `.ok()` / `let _ =`，否则 unused_must_use 警告。
- **PowerShell 控制台是 GBK，源文件是 UTF-8**：用 `type`/`Get-Content` 打印中文注释会乱码，文件本身没坏，不要去"修复"编码。
- **托盘菜单"退出"会 `taskkill /F /IM llama-server.exe` 然后 `process::exit(0)`**：在开发机上测试退出路径会杀掉所有正在运行的 llama-server。
- 未跟踪的 `src/main_old.rs`、`test.txt`、`check.log` 是遗留/临时文件，不是源码，不要参考、不要提交。`check.log`、`/target` 已在 .gitignore。

## 结构与入口

- `main.rs` — 入口。启动托盘线程（独立 Win32 消息循环，经 `SHOW_WINDOW_FLAG: AtomicBool` 请求主窗口显示）；加载中文字体（`C:\Windows\Fonts\simhei.ttf` 等候选列表，字体缺失是常见的中文方框问题根源）；强制浅色主题；`eframe::run_native` → `app::LlmCppApp`。
- `app.rs` — 全部界面：对话 / 硬件与推荐 / 设置三个 Tab。
- `server.rs` — llama-server 子进程管理：启动参数拼装（`-a` 别名、`--mmproj`、`--flash-attn`、extra_args 等）、`/health` 轮询（180 秒超时，mpsc 通知状态）、`/v1/chat/completions`（ureq 3，阻塞式，跑在独立线程）。
- `hardware.rs` — 硬件检测（nvidia-smi 优先，WMI 兜底；详见 README 的显存检测说明）。
- `models.rs` — 扫描 `.gguf`，按显存/内存给出推荐档位。
- `config.rs` — serde 配置，存 `%APPDATA%\llmcpp-gui\config.json`。**新增配置字段必须加 `#[serde(default)]`**，否则旧配置文件反序列化失败。
- `ui_kit.rs` — 设计系统（颜色令牌、卡片、按钮、pill）。**改 UI 前先读 `UI_DESIGN.md`**：所有颜色显式指定不依赖系统主题，令牌如 ACCENT `#4A6CF7`、CANVAS `#F6F8FC`，浅色主题是强制的。
- 图标：窗口图标运行时读 `assets/icon.png`；托盘用嵌入的 ico 资源。`examples/gen_icon.rs` 与根目录 `gen_icon.rs` 是图标生成脚本，不属于构建。

## 发布

- **版本跟随发布**：发布 vX.Y.Z 时把 Cargo.toml 的 `version` 同步改为 X.Y.Z（0.1.2 起），随发布一起提交。
- 发布方式：`gh release create vX.Y.Z --title "..." --notes "..." llmcpp-gui.exe`（GitHub CLI；release-notes.md 的说明文字别带 `^` 之类转义残留）。
- `release.bat`/`publish.bat`/`commit.bat` 是未跟踪的本地辅助脚本，内含硬编码的旧版本号与路径，不要照抄，以本文件的流程为准。

## 平台限制

代码无条件使用 windows crate、`std::os::windows`、`taskkill`、系统字体路径（`server.rs` 之外的 Windows 代码没有 `#[cfg(windows)]` 门控），本仓库只能在 Windows 上构建和运行。
