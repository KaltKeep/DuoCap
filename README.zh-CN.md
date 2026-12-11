# DuoCap

[English](README.md) · **简体中文**

![平台](https://img.shields.io/badge/platform-Windows-0078D4)
![Rust](https://img.shields.io/badge/rust-1.77%2B-orange)
![License](https://img.shields.io/badge/license-MIT-green)

极简的 Windows 离线截图工具。按下热键，画面直接落盘——没有预览窗口，没有弹窗，只有一声轻响。

![DuoCap 设置界面（日间主题 · 紫罗兰配色）](docs/preview-zh.png)

## 功能

DuoCap 常驻系统托盘。按下热键（默认 Ctrl + Alt + A）后，截图会直接编码写入磁盘。成功与失败用不同的提示音区分，每次截图都会记入日志，可从托盘打开查看。

- **只用热键** — 默认 `Ctrl + Alt + A`；F1–F24 可以单独使用，其他按键需要搭配 Ctrl / Alt / Shift / Win。可在设置里重新录制，支持检测是否被占用；休眠唤醒后自动重新注册。
- **截图范围** — 所有屏幕拼接成一张、鼠标所在屏幕、或主屏。按显示器声明 DPI 感知，混合缩放与负坐标副屏都不会错位；HDR 桌面（10 位或 FP16）会转换为 sRGB。
- **保存** — PNG、JPG（质量 1–100）、WebP。命名规则支持 `{prefix}` `{date}` `{time}` `{ms}` `{screen}`。同名文件不会被覆盖，自动追加 `_1`、`_2`。
- **自动回退** — 设定的目录失效（被删除、U 盘拔出）或不可写时，改存到 `图片\DuoCap`，并以失败音提醒、记入日志。
- **提示音** — 成功可选清脆 / 柔和 / 相机快门 / 无，失败可选低沉 / 警示双音，音量分别可调。
- **托盘** — 左键单击打开设置；截图成功时图标短暂闪光，热键不可用或启动项被任务管理器禁用时显示红点。
- **开机自启** — 通过当前用户的注册表启动项实现，不需要管理员权限。每次启动都会把启动项刷新为当前 exe 路径；记录缺失或被任务管理器禁用时，设置页会明确提示，而不是悄悄失效。
- **日志** — JSON Lines 格式，最多保留 1000 条或 30 天。“复制诊断信息”会生成一份环境报告，方便反馈问题。
- **外观** — 一键切换日间 / 夜间（首次启动跟随 Windows 应用模式，点过之后记住选择）；内置 7 种配色：紫罗兰、海蓝、青碧、森绿、琥珀、玫瑰、石墨，每种都配了对应的日间与夜间色值。保存状态、主题切换、配色选择与 GitHub 入口都放在左栏。
- **中英切换** — 首次启动跟随 Windows 显示语言，可在左栏顶部切换，托盘菜单同步更新。
- **完全离线** — 程序不发起任何网络请求。

## 运行要求

- Windows 10 / 11（64 位）
- WebView2 运行时（Windows 11 自带；Windows 10 通常也已安装）
- 自行编译需要：Rust 1.77+ 与 Tauri 2 CLI。不需要 Node.js，前端是原生 HTML/CSS/JS。

## 从源码构建

```powershell
git clone https://github.com/KaltKeep/DuoCap.git
cd DuoCap/src-tauri
cargo install tauri-cli --version "^2"   # 只需执行一次
cargo tauri build
```

可执行文件与安装包输出到 `src-tauri/target/release/bundle/`。
开发调试在同一目录执行 `cargo tauri dev`。

暂未发布预编译版本。

## 发布流程

1. 修改 `src-tauri/tauri.conf.json` 与 `src-tauri/Cargo.toml` 里的版本号。
2. 在 `docs/release-notes/vX.Y.Z.md` 写好发布说明。
3. 提交后推送标签：

```powershell
git tag v0.2.0
git push origin v0.2.0
```

`Release` 工作流会在 `windows-latest` 上构建 MSI/NSIS 安装包，并用该说明文件创建 GitHub Release。在 Actions 页面手动运行工作流时只上传构建产物，不创建 Release。

`main` 分支的每次 push 与 PR 都会通过 `CI` 工作流在 Windows 上执行 `cargo check`。

## 使用方法

1. 启动 DuoCap，它只驻留在托盘，不显示窗口。
2. 按 **Ctrl + Alt + A**（或自己设置的热键）截图。
3. 到 `图片\DuoCap` 或设置里选定的目录取图。
4. 右键托盘图标可打开设置、打开截图文件夹或退出。

## 文件位置

| 路径 | 内容 |
| --- | --- |
| `%APPDATA%\DuoCap\config.json` | 设置（原子写入；损坏的配置会备份为 `.corrupt-*`） |
| `%APPDATA%\DuoCap\screenshot.log.jsonl` | 每次截图一条 JSON 记录 |
| `%USERPROFILE%\Pictures\DuoCap` | 默认截图目录 |

## 已知限制

- 仅支持 Windows；采集基于 DXGI Desktop Duplication。
- 受 DRM 保护的内容无法截取（系统接口会将其屏蔽）。
- 锁屏与安全桌面无法截取。
- 界面仅提供中文与英文。

## 许可证

[MIT](LICENSE)
