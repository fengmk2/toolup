# Toolup 原型

[product-design.md](../product-design.md) 第 10 节的第一步：三个验证原型。代码只用来验证，不进产品。日期：2026-12-09。

| 原型 | 目录 | 状态 |
|---|---|---|
| 官方二进制直装 | [direct-install](direct-install) | macOS arm64、Linux x64、Linux arm64 跑通 |
| TUI 打包 | [tui-app](tui-app) | macOS arm64、Linux x64、Linux arm64、Windows x64 跑通。Windows 控制台里的画面还没有人看过 |
| WinGet 读取 | [winget-read](winget-read) | 探测脚本在两台 GitHub 的 Windows 运行器上跑过，读取方式有了结论 |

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
| Alpine 3.21 x64、Debian bookworm x64 容器 | 运行装好的 x64 版 rg 和 jq | 通过。这两项在 arm64 主机上经 Docker 的指令翻译运行 |
| Ubuntu 26.04 x64 和 Ubuntu 24.04 arm64（GitHub Actions 的运行器，真实硬件架构） | 编译原型，跑完整流程，再把装好的文件放进 Alpine 容器运行 | 通过 |

rg 和 jq 的 Linux 发布包都是静态链接，同一个文件在 musl 和 glibc 发行版上都能运行。

### 对设计的影响

- **Toolup 自己的 Linux 二进制要静态链接。** 在 Debian 里编译出的原型放进 Alpine 无法启动。NSH 预编译的 TUI 宿主动态链接 glibc（见第 2 节）。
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

### Linux 和 Windows 上的结果

GitHub Actions 在三台运行器上打包并运行了同一个应用（NSH 0.9.0，Rust 1.100.1），跑了三轮：前两轮从零编译，第三轮恢复了第二轮存下的构建缓存。工作流是 [prototypes.yml](../.github/workflows/prototypes.yml)。

| 项目 | Linux x64（Ubuntu 26.04） | Linux arm64（Ubuntu 24.04） | Windows x64（Windows Server 2025） |
|---|---|---|---|
| `nsh package --target tui` | 成功，两轮分别 14.4 和 18.4 分钟 | 成功，两轮都是 12.4 分钟 | 成功，两轮分别 35.4 和 21.5 分钟 |
| 可执行文件 | 83.9 MB，`tar.gz` 27.6 MB | 80.5 MB，`tar.gz` 28.3 MB | 67.4 MB，`tar.gz` 24.7 MB |
| 链接 | 动态链接 glibc（`libc`、`libm`、`libgcc_s`），要求 glibc 2.43 | 同样的库，要求 glibc 2.39 | 没有查 |
| 放进 Alpine 3.21 | 起不来：`exec /app/toolupproto: no such file or directory` | 同左 | 不适用 |
| 在终端里运行 | 通过：tmux 里出首屏，键盘按下按钮，Ctrl+C 退出，退出码 0 | 通过，同左 | 程序在独立的控制台里启动，8 秒后仍在运行。CI 读不到画面 |
| `nsh test --target tui --release` | 通过，8.9 分钟 | 通过，6.1 分钟 | 通过，10.9 分钟 |
| NSH 预编译的 TUI 宿主 | 动态链接 glibc，要求 glibc 2.39 | 同左 | 没有查 |
| 构建目录 | 4.0 GB，缓存压缩后 984 MB | 4.0 GB，缓存压缩后 969 MB | 3.8 GB，缓存压缩后 998 MB |
| 整个作业，从零编译 | 28.1 分钟 | 19.1 分钟 | 34.5 分钟 |
| 整个作业，恢复缓存后 | 1.6 分钟 | 1.4 分钟 | 3.0 分钟 |

三点说明：

- 同一份代码，两轮的打包耗时差别很大（Windows 相差 14 分钟）。GitHub 的运行器之间有波动，单次耗时不能当基准。
- 第一轮的测试没有加 `--release`，在 Linux 上用了 20 到 23 分钟：`nsh test` 又编译了一遍调试版宿主。加上之后，宿主复用打包时的构建，只要 3 到 8 秒。剩下的几分钟花在另一遍编译上：这一步在 `dev` 配置下编译了 176 个 crate，打包那一步用的是 NSH 自己的 `describe` 配置，两边的产物不共用。
- 恢复缓存用 40 到 50 秒。之后 cargo 只重新编译应用自己的三个 crate（应用的 crate、`describe` 程序、宿主），打包在 Linux 上用 17 到 20 秒，在 Windows 上用 72 秒。

### 对设计的影响

- **体积。** macOS 上可执行文件 73 MB，压缩后 24 MB；去掉符号表是 51.6 MB，压缩后 21.5 MB。Linux 上是 80 到 84 MB，压缩后 28 MB。NSH 的 TUI crate 固定带上了编辑器、富文本、语法高亮、图表和终端组件，应用这一侧裁不掉。对一个要装到远程服务器上的终端工具，这个体积偏大。
- **表格会接管 Tab。** 焦点进入 `DataTable` 后，Tab 和方向键在单元格之间移动，按 Escape 才离开。Toolup 的主界面以表格为主，快捷键要按这个行为设计。应用自己的快捷键优先级高于这些默认行为。
- **Rust 侧的同步调用会拖慢首屏。** 原型同步执行 6 次 `--version`。正式实现里，检测要放进异步任务，界面先出来再填数据。
- **Linux 版依赖 glibc，要求的版本跟着构建机走。** 在 Ubuntu 26.04 上打包的可执行文件要求 glibc 2.43，在 Ubuntu 24.04 上打包的要求 2.39，NSH 预编译的宿主也要求 2.39。Ubuntu 22.04（2.35）、Debian 12（2.36）、RHEL 9（2.34）都低于这个版本，Alpine（musl）上直接起不来。远程开发机常常比 Ubuntu 24.04 旧，所以发布包要在更旧的发行版上构建，构建机的 glibc 版本就是支持的下限。musl 版本要在 Alpine 里构建，NSH 能否在 musl 上编译还没有验证。
- **每个平台各自构建，首次构建慢。** 发布流程要在 macOS、Linux、Windows 的 x64 和 arm64 上各打包一次。NSH 要从源码编译它的全部 crate：首次构建在本机（macOS arm64）约 2.5 分钟，在 GitHub 的 Linux 运行器上 12 到 18 分钟，在 Windows 运行器上 21 到 35 分钟。CI 要缓存构建目录：每个平台约 4 GB，压缩后约 1 GB，GitHub 每个仓库的缓存上限是 10 GB。恢复缓存后，整个作业在 Linux 上约 1.5 分钟，在 Windows 上 3 分钟。
- **测试加 `--release`。** `nsh test --target tui` 默认再编译一遍调试版宿主。加上 `--release`，它复用打包时编译的宿主：Linux 运行器上这一步从 20 多分钟降到 6 到 9 分钟，本机在打包之后跑只要 15 秒。
- **每次运行留一个日志文件。** 宿主在系统临时目录写 `nsh-tui-host-<进程号>.log`，原型的两次运行留下两个空文件。正式版要指定日志位置并清理。

### 没有覆盖

- Windows 控制台里的画面。CI 只确认了程序能启动并保持运行。Windows arm64 没有跑。
- 在旧发行版上构建（降低 glibc 要求）和 musl 构建。
- 真实的终端模拟器（Terminal.app、iTerm2、Windows Terminal）和 SSH 会话。
- 中文和其他宽字符的显示。
- 应用怎样读取命令行参数。`toolup list --json` 这类子命令要和 TUI 共用一个可执行文件，文档说宿主把命令行留给应用，没有验证。

## 3. WinGet 读取

[probe.ps1](winget-read/probe.ps1) 是一个只读的探测脚本：它不安装东西，不接受任何协议。它依次尝试五种读取方式，写出一份 JSON 报告。

GitHub Actions 在两台运行器上各用 Windows PowerShell 5.1 和 PowerShell 7.6 运行了它。运行前，工作流在运行器上装了 `Microsoft.WinGet.Client` 模块 1.29.380。

| 读取方式 | Windows 11 arm64（winget 1.29.380） | Windows Server 2025 x64（winget 1.11.510） |
|---|---|---|
| `winget list` 的表格 | 失败，退出码 `0x8A150046`：还没有接受 `msstore` 源的协议 | 同样失败，输出里还混着源更新的进度条 |
| `winget list --output json` | 没有这个参数 | 没有这个参数 |
| `winget export` | 被同一个协议挡住，导出 0 个包 | 同左 |
| 模块的 `Get-WinGetPackage` | 两种 PowerShell 都成功：105 个包，48 个有来源，24 个有更新。5.1 用 7.6 秒，7.6 用 1.2 秒 | 两种 PowerShell 都失败，错误 `0x800706BA`（RPC 服务器不可用） |
| 从普通进程激活 COM 接口 | 成功 | 成功 |

`Get-WinGetPackage` 返回的字段：`Id`、`Name`、`InstalledVersion`、`Source`、`IsUpdateAvailable`、`AvailableVersions`。没有来源的程序，`Id` 形如 `ARP\Machine\Arm64\Mozilla Firefox`。

### 结论

- **不解析命令行输出。** `winget list` 没有 JSON 输出，新机器上会被源协议挡住，输出里还有进度条。
- **模块对 PowerShell 版本的要求有了答案。** 1.29.380 在 Windows PowerShell 5.1 和 PowerShell 7.6 上都能用。
- **模块不能当主路径。** 它要先从 PowerShell Gallery 安装，而且在 Windows Server 那台运行器上直接失败。那台机器的 winget 是 1.11.510，模块是 1.29.380，版本差距可能是原因，没有验证。
- **走 COM 接口。** 模块是 COM 接口 `Microsoft.Management.Deployment` 的封装。两台机器上，普通进程都能激活它的 `PackageManager`。Toolup 的 Rust 核心直接调用这个接口，就不依赖 PowerShell 和模块。
- **模块读取时没有要求接受源协议，命令行要求。** 安装和更新如果走命令行，Toolup 要把协议展示给用户，由用户决定是否接受。

### 没有覆盖

- 用 Rust 经 COM 接口列出已安装的包。目前只验证了对象能创建，下一步要写这个原型。Windows Server 上模块的失败说明，那里的 COM 服务可能也列不出包。
- 真实的 Windows 11 x64 开发机。GitHub 的运行器是服务器系统或 arm64，预装软件和普通开发机不同。
- 非英文系统。两台运行器的界面语言都是 en-US。
- Windows 11 arm64 上，Windows PowerShell 5.1 找不到 `winget` 命令，PowerShell 7 能找到（在 `%LOCALAPPDATA%\Microsoft\WindowsApps`）。原因没有查。Toolup 自己定位 winget 时要按完整路径找。
