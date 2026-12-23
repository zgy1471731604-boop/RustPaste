# RustPaste

Windows 桌面快捷输入工具。给常用文本绑定左 Win 组合键，在任意支持模拟键盘输入的窗口中直接输入。多条内容共用快捷键时，程序会在鼠标附近弹出选择菜单。

**[下载 RustPaste.exe](https://github.com/zgy1471731604-boop/RustPaste/releases/latest/download/RustPaste.exe)** · [版本与校验文件](https://github.com/zgy1471731604-boop/RustPaste/releases) · Windows x64 · Rust / Win32

![RustPaste 管理界面，使用虚构示例](docs/preview.png)

> [!WARNING]
> **从 v1.1.0 起，默认输入并复制。** 展开后的完整文本可能留在 Win + V 历史中。输入敏感内容前，请右键托盘图标选择「仅输入」。切换模式不会删除已有记录。
>
> INI 中的内容以明文保存。界面的圆点只遮挡显示。请勿用它保存高价值凭据、分享个人配置，或在 Issue 中粘贴真实内容。按快捷键前请确认输入焦点。

## 快速上手

1. 将 EXE 放在自己有写入权限的独立文件夹中，双击运行。无需安装 Rust。
2. 点击 **新增**，填写菜单名称和模板，例如 `日报-%YYYY%-%MM%-%DD%`。
3. 选择左 Win 加 A–Z 或 0–9，点击保存。建议先在记事本里用示例文本试用。
4. 同键只有一项时直接输入。多项时从菜单中选择，按 Esc 取消。选中列表条目，点击 **上移** 或 **下移** 即可同步菜单顺序。

日期在输入时按本机时间展开。点击关闭会收起到托盘，左键打开主窗口，右键可暂停、重新加载或退出。快捷键可能覆盖 Windows 原有组合键，暂停后可恢复系统行为。

## 从 QuickTextPaste 导入

先退出旧程序。将自己的 INI 和 EXE 放在同一目录。程序依次查找以下文件。

1. `RustPaste.ini`
2. `QuickTextPaste.ini`
3. 唯一一份 `*_QuickTextPaste.ini`

有多份日期备份时，可把选定的文件拖到 EXE 图标上。首次保存或排序会写入同目录的 `RustPaste.ini`，保留原始 QuickTextPaste 文件。如果已有 RustPaste 配置，请先退出并自行备份，不会自动合并。

支持 UTF-16LE（带 BOM）和 UTF-8 的部分 QuickTextPaste 配置，包括左 Win 加字母或数字、菜单名称、顺序及上述三个日期变量。其他命令和占位符可能按字面输入，不支持的快捷键可能导致加载失败。请先用非敏感内容核对效果。

## 工作方式

右键托盘图标可选择「输入并复制」（默认）、「仅输入」或「仅复制」。切换后，程序在 EXE 旁的 RustPaste.mode 文件中记住选择。程序使用 Windows 低级键盘钩子识别组合键，通过 SendInput 输入 Unicode 文本。目标窗口权限更高或不接受模拟输入时，输入可能失败。

复制会覆盖当前剪贴板。开启剪贴板历史后，可按 Win + V 查找日期展开后的文本。程序请求 Windows 禁止该条目跨设备同步，但其他本机程序仍可读取剪贴板。处理敏感内容建议先选「仅输入」。切换模式不会清除已有记录。

## 本地构建

使用 Windows x64 和稳定版 Rust 工具链，无第三方 crate 依赖。

```powershell
cargo test --locked
cargo build --release --locked
```

生成文件位于 `target/release/RustPaste.exe`。桌面测试需要能够创建独立 Windows 桌面的会话。发布版本未签名，下载后可用 `Get-FileHash .\RustPaste.exe -Algorithm SHA256` 与同版校验文件比对。
