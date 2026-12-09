# Toolup 原型

[product-design.md](../product-design.md) 第 10 节的第一步：三个验证原型。代码只用来验证，不进产品。日期：2026-12-09。

| 原型 | 目录 | 状态 |
|---|---|---|
| 官方二进制直装 | [direct-install](direct-install) | macOS arm64、Linux x64、Linux arm64 跑通 |
| TUI 打包 | [tui-app](tui-app) | macOS arm64 跑通，Linux 和 Windows 还没有验证 |
| WinGet 读取 | [winget-read](winget-read) | 探测脚本已写好，还没有在 Windows 上运行 |

## 1. 官方二进制直装

一个 Rust 命令行程序，按内嵌的配方（[recipes.json](direct-install/recipes.json)）安装 rg 和 jq。

```sh
cd direct-install
cargo run --release -- latest rg jq
cargo run --release -- install rg jq --root /tmp/toolup-proto
cargo run --release -- install rg --root /tmp/toolup-proto --target linux-x64
cargo run --release -- uninstall rg jq --root /tmp/toolup-proto
```

### 验证了什么

| 问题 | 结果 |
|---|---|
| 不用 GitHub API 能拿到最新版本号吗 | 能。对 `releases/latest` 发一个 HEAD 请求，从跳转后的地址读出标签。全程 0 次 API 调用，匿名额度保持 60/60 |
| 下载地址能按规则拼出来吗 | 能。`releases/download/<标签>/<文件名>`，文件名模板写在配方里。jq 的标签带前缀（`jq-1.8.2`），配方里用标签模板处理 |
| SHA-256 从哪来 | 两个项目都随发布包提供校验文件：ripgrep 每个包一个 `.sha256`，jq 整个版本一个 `sha256sum.txt`。原型边下载边计算，不一致就删除并报错 |
| 落盘结构 | `data/tools/<工具>/<版本>/` 放解压内容，`bin/<命令>` 是指向它的相对符号链接，`data/installed.json` 记录版本、来源地址和 SHA-256 |
| 更新 | 先装新版本，原子替换符号链接，再删旧版本目录。jq 1.7.1 升到 1.8.2 验证过 |
| 卸载 | 删除链接、工具目录和记录，目录里不留文件 |
| 耗时 | 每个工具 0.2 到 1.4 秒，3 个 HTTP 请求 |

### 在哪些环境里跑过

| 环境 | 做了什么 | 结果 |
|---|---|---|
| macOS arm64（本机） | 完整流程，运行装好的 rg 和 jq | 通过 |
| Debian bookworm arm64 容器（glibc） | 在容器里编译原型，跑完整流程 | 通过 |
| Ubuntu 24.04 arm64 容器（glibc，镜像里没有 CA 证书） | 用上一步编译的二进制跑安装 | 通过，HTTPS 用程序自带的根证书 |
| Alpine 3.21 arm64 容器（musl） | 运行装好的 rg 和 jq | 通过 |
| Alpine 3.21 x64、Debian bookworm x64 容器 | 运行装好的 x64 版 rg 和 jq | 通过。这两项在 arm64 主机上经 Docker 的指令翻译运行，没有在真实的 x64 机器上跑 |

rg 和 jq 的 Linux 发布包都是静态链接，同一个文件在 musl 和 glibc 发行版上都能运行。

### 对设计的影响

- **Toolup 自己的 Linux 二进制要静态链接。** 在 Debian 里编译出的原型放进 Alpine 无法启动。NSH 预编译的 TUI 宿主链接的是哪种 C 库，要在 Linux 阶段确认。
- **校验文件和发布包同源。** 它能发现下载损坏，挡不住发布页本身被篡改。要挡住后者，需要在我们签名的目录里按版本写入 SHA-256，代价是上游每发一个版本，目录都要先更新。这是一个待定的决策。
- **自带根证书在企业代理下会失败。** 代理用自签证书时需要读取系统证书，设置里要有对应选项。
- **压缩包里的链接条目。** 原型遇到符号链接或硬链接直接报错。rg 的包里没有，正式实现要决定是支持还是拒绝。

### 没有覆盖

Windows（zip 包、`.exe`、用复制代替符号链接、写入 PATH）；代理和镜像；断点续传和重试；并发安装时的加锁；jq 随包提供的 `jq-attestation.json` 签名证明。

## 2. TUI 打包

用 `nsh init --template mixed` 生成的应用：TSX 界面加一个自带的 Rust crate，和设计稿 D7 的架构同形。界面是一个 `DataTable`，数据来自 Rust crate：它在 PATH 上找 git、rg、jq、node、cargo、brew，并运行各自的 `--version`。

```sh
cd tui-app
nsh package . --target tui
".nsh/out/Toolup Proto/toolupproto"
nsh test --target tui
```

打包出的应用在 110 列的终端里的首屏（用户目录缩写成了 `~`）：

```text
Toolup prototype: 6 tools on PATH

Tool        Version                            Path
git         git version 2.54.0 (Apple Git-157) /usr/bin/git
rg          ripgrep 15.1.0                     /opt/homebrew/bin/rg
jq          jq-1.7.1-apple                     /usr/bin/jq
node        v26.14.0                           ~/.local/share/vite-plus/bin/node
cargo       cargo 1.102.0 (b5c018a28 2026-12-0…~/.cargo/bin/cargo
brew        Homebrew 7.0.19-2-g1cb0bdd         /opt/homebrew/bin/brew

 Press me  Not pressed yet
```

### 验证了什么

| 问题 | 结果 |
|---|---|
| NSH 有官方的 TUI 打包吗 | 有。v0.9.0 的 `nsh package --target tui`。设计稿早期版本写的"没有"是错的 |
| 带 Rust crate 的应用能打包吗 | 能。NSH 用这个 crate 编译出应用专属的终端宿主。首次打包 148 秒，其中 112 秒在编译宿主 |
| 产物是什么 | 一个目录：73 MB 的可执行文件，旁边的 `nsh/` 里是 `bundle.nshc`（1.9 KB）和 `app.json`；外加同内容的 `tar.gz`（24 MB）。可执行文件只链接系统库 |
| 能脱离 `nsh` 命令独立运行吗 | 能。从另一个目录经符号链接启动，也能找到 `nsh/` 目录 |
| 启动速度 | 1.4 秒内出首屏，其中包含 Rust 侧同步执行的 6 次 `--version` |
| TSX 能调用 Rust 吗 | 能。`Tools.detect()` 返回 JSON 字符串，`DataTable` 直接显示 |
| 键盘 | Tab 进入表格，Escape 离开，再按 Tab 到按钮，Enter 按下 |
| 鼠标 | 点击按钮生效 |
| 退出 | Ctrl+C 退出，退出码 0 |
| 自动化测试 | `nsh test --target tui` 通过：它在内存终端里经 TUI 宿主运行应用的测试，不需要真实终端 |

键盘、鼠标和截屏是在一个独立的 tmux 会话里做的。

### 对设计的影响

- **体积。** 可执行文件 73 MB，压缩后 24 MB；去掉符号表是 51.6 MB，压缩后 21.5 MB。NSH 的 TUI crate 固定带上了编辑器、富文本、语法高亮、图表和终端组件，应用这一侧裁不掉。对一个要装到远程服务器上的终端工具，这个体积偏大。
- **表格会接管 Tab。** 焦点进入 `DataTable` 后，Tab 和方向键在单元格之间移动，按 Escape 才离开。Toolup 的主界面以表格为主，快捷键要按这个行为设计。应用自己的快捷键优先级高于这些默认行为。
- **Rust 侧的同步调用会拖慢首屏。** 原型同步执行 6 次 `--version`。正式实现里，检测要放进异步任务，界面先出来再填数据。
- **每个平台各自构建。** 发布流程要在 macOS、Linux、Windows 的 x64 和 arm64 上各打包一次，首次构建约 2 分钟。
- **每次运行留一个日志文件。** 宿主在系统临时目录写 `nsh-tui-host-<进程号>.log`，原型的两次运行留下两个空文件。正式版要指定日志位置并清理。

### 没有覆盖

- Linux 和 Windows 上的打包和运行。设计稿要求三个平台各跑一次，目前只有 macOS arm64。
- 真实的终端模拟器（Terminal.app、iTerm2、Windows Terminal）和 SSH 会话。
- 中文和其他宽字符的显示。
- NSH 预编译的 Linux TUI 宿主链接的 C 库（见第 1 节）。
- 应用怎样读取命令行参数。`toolup list --json` 这类子命令要和 TUI 共用一个可执行文件，文档说宿主把命令行留给应用，没有验证。

## 3. WinGet 读取

[probe.ps1](winget-read/probe.ps1) 是一个只读的探测脚本，在 Windows 上依次尝试四种读取方式并写出一份 JSON 报告：

1. `winget list` 的表格输出：表头是否随系统语言变化，单元格是否被截断。
2. `winget list --output json`：微软文档里没有这个参数，脚本确认它是否存在。
3. `winget export`：文档化的 JSON，但只包含某个源认识的包。
4. PowerShell 模块 `Microsoft.WinGet.Client` 的 `Get-WinGetPackage`（只在模块已安装时运行，脚本不会安装它）。
5. 从普通进程激活 WinGet 的 COM 接口。脚本里的类 ID 是凭记忆写的，失败不代表接口不可用。

在一台 Windows 机器上用两种 PowerShell 各运行一次：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File probe.ps1
pwsh -NoProfile -File probe.ps1
```

这个脚本没有在 Windows 上运行过，本机也没有 PowerShell，语法都没有检查。报告里每种方式带最多 5 个包名作为样例，发出来之前先看一眼。

模块对 PowerShell 版本的要求有两种说法：PowerShell Gallery 上写最低 5.1，一个第三方文档站写只支持 7.2 以上。两次运行的报告能回答这个问题。
