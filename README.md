# llm.cpp 控制台（Rust / egui）

一个 Windows 桌面应用：自动检测电脑硬件（CPU / 内存 / GPU 显存），根据配置推荐合适的 GGUF 模型与运行参数，启动 llama-server.exe，并在应用内提供聊天界面。

## 功能

- 硬件检测：CPU 型号与核心数、内存容量、磁盘可用空间；通过 nvidia-smi 与 WMI 检测 NVIDIA / AMD / Intel 显卡及显存。
- 智能推荐：按显存/内存自动推荐 1.5B 到 70B 的模型规格、量化等级、上下文长度、线程数与 GPU 卸载层数。
- 模型管理：扫描指定目录下的 .gguf 文件，识别参数量与量化格式，标注是否可装入显存/内存。
- 自动适配：选择模型时按其实际体积与硬件自动设置 GPU 卸载层数、上下文长度和线程数（设置页可关闭）。
- 服务管理：一键启动/停止 llama-server，实时查看服务日志，隐藏控制台窗口。
- 内置聊天：通过 OpenAI 兼容 API（/v1/chat/completions）对话，支持系统提示词、温度、最大 token 数。

## 构建

    cargo build --release

产物：target\release\llmcpp-gui.exe。首次编译会自动下载依赖，需要联网。

## 使用

1. 下载 llama.cpp Windows 预编译包（https://github.com/ggml-org/llama.cpp/releases），解压后得到 llama-server.exe。
2. 下载 GGUF 模型（推荐 https://huggingface.co/models?other=gguf ，如 Q4_K_M 量化）。
3. 打开应用，在「设置」页：
   - 选择 llama-server.exe 路径；
   - 选择模型目录并点击「刷新」；
   - 选择要运行的模型（会自动适配参数，绿色提示会显示结果）；如需手动调参，可关闭「选择模型时自动适配运行参数」后修改端口、上下文、线程、GPU 层数等。
4. 在「硬件与推荐」页查看检测结果；可点击推荐卡的「应用此推荐」按钮一键填入参数（GPU 层数 -1 表示全部卸载到 GPU）。
5. 回到「对话」页，点击「启动服务」，等待状态变为「就绪」，即可输入消息（Ctrl+Enter 或点击发送）。

配置自动保存在 %APPDATA%\llmcpp-gui\config.json。

诊断：在命令行运行 llmcpp-gui.exe --print-hardware（仅调试构建有控制台输出），可直接打印硬件检测结果与推荐配置，便于排查识别问题。

## 显存检测说明

- NVIDIA 显卡优先用 nvidia-smi 获取精确显存。
- 其他显卡通过 WMI 的 Win32_VideoController 获取。由于该字段为 32 位，显存 4GB 以上时常被截断，应用会将约 4GB 的可疑值视为未知（界面不显示容量），此时推荐逻辑退化为按内存估算，可手动调整 GPU 层数。
- 集成显卡（Intel UHD / Iris 等）会被识别，但显存通常显示为 0，属于正常现象。

## 常见问题

- 启动后立即退出：检查 exe 路径、模型路径是否有效，打开底部「日志」页查看报错。
- 中文显示方框：应用会加载 C:\Windows\Fonts\simhei.ttf 等系统字体；若系统精简过字体，可自行放入一个 .ttf 中文字体并修改 main.rs 中的候选列表。
- 回答很慢：降低模型规格、减少上下文长度、增加 GPU 层数，或确认显卡驱动支持 CUDA / Vulkan。
