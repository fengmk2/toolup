# Toolup 原型

[product-design.md](../product-design.md) 第 10 节的第一步：三个验证原型。代码只用来验证，不进产品。日期：2026-12-09。

| 原型 | 目录 | 状态 |
|---|---|---|
| 官方二进制直装 | [direct-install](direct-install) | macOS arm64、Linux x64、Linux arm64 跑通 |
| TUI 打包 | [tui-app](tui-app)、[tui-linux](tui-linux) | macOS arm64、Linux x64、Linux arm64、Windows x64 跑通。Windows 控制台里的画面还没有人看过。Linux 包对着 glibc 2.17 链接后在 13 个 glibc 发行版镜像上运行，musl 静态构建在 Alpine 上运行 |
| WinGet 读取 | [winget-read](winget-read)、[winget-com](winget-com) | 读取方式选定为 COM 接口。Rust 原型在 Windows 11 arm64 和 Windows Server 2025 x64 上列出了已安装的包 |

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

- **Toolup 自己的 Linux 二进制要静态链接。** 在 Debian 里编译出的原型放进 Alpine 无法启动。NSH 预编译的 TUI 宿主动态链接 glibc。TUI 应用的 musl 静态构建已经验证（见第 2 节）。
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

### 降低 glibc 要求，以及 musl 构建

工作流是 [tui-linux.yml](../.github/workflows/tui-linux.yml)，脚本在 [tui-linux](tui-linux)。每种包都放进 14 个发行版的容器，用 [ci-run.sh](tui-app/ci-run.sh) 跑一遍：tmux 里出首屏，键盘按下按钮，Ctrl+C 退出，退出码 0。x64 在 Ubuntu 26.04 的运行器上构建，arm64 在 Ubuntu 24.04 的运行器上构建。

镜像按 C 库从旧到新：CentOS 7（glibc 2.17）、Amazon Linux 2（2.26）、AlmaLinux 8（2.28）、Debian 11 和 Ubuntu 20.04（2.31）、AlmaLinux 9 和 Amazon Linux 2023（2.34）、Ubuntu 22.04（2.35）、Debian 12（2.36）、openSUSE Leap 15.6（2.38）、Ubuntu 24.04（2.39）、Debian 13（2.41）、Fedora（2.44）、Alpine 3.21（musl）。

| 包 | 要求 | 可执行文件（x64 / arm64） | 能运行的镜像 |
|---|---|---|---|
| 在运行器上直接打包，x64 | glibc 2.43 | 83.9 MB | 只有 Fedora |
| 在运行器上直接打包，arm64 | glibc 2.39 | 80.5 MB | Ubuntu 24.04、Debian 13、Fedora |
| 用 zig 对着 glibc 2.28 链接 | glibc 2.28 | 62.2 MB / 56.0 MB | AlmaLinux 8 起的 11 个 |
| 用 zig 对着 glibc 2.17 链接 | glibc 2.17 | 62.2 MB / 56.0 MB | 全部 13 个 glibc 镜像 |
| musl 静态构建 | 不依赖系统的 C 库 | 59.1 MB / 53.3 MB | 全部 14 个，包括 Alpine |

**构建搬不进旧发行版。** NSH 0.9.0 的 `nsh` 工具自己要求 glibc 2.39，`nsh package --target tui` 只为本机构建，没有指定目标的选项。下面两种做法都把构建留在运行器上。

**抬高要求的符号很少。** 直接打包的可执行文件里，版本高于 2.28 的符号在 arm64 上有 32 个，在 x64 上有 38 个：数学函数（`exp`、`log`、`pow`、`hypot`，x64 上还有 glibc 2.43 的 `acosf` 等 6 个）、glibc 2.34 并入 `libc` 的 pthread 函数、`fstat` 一类，以及 `gettid`、`pidfd_spawnp` 等几个新函数。对着 2.17 链接时没有报缺符号。

**glibc 版：只换链接器。** [relink.sh](tui-linux/relink.sh) 设置 `CARGO_TARGET_<三元组>_LINKER`，指向 [zig-link.sh](tui-linux/zig-link.sh)，后者调用 `cargo-zigbuild zig cc -- -target <架构>-linux-gnu.<版本>`。NSH 启动的 cargo 继承环境变量，`nsh package` 照常跑完，产出完整的包和 `tar.gz`。链接出的文件加载 `libc`、`libm`、`libpthread`、`libdl`，不再加载 `libgcc_s`。用的是 zig 0.17.1 和 cargo-zigbuild 0.24.1，都用 pip 安装。

- cargo 把链接器的路径算进重新编译的判断。换了链接器，第一次要全部重新编译：x64 用了 19 分钟，arm64 用了 13 分钟。恢复缓存后，链接一次 10 到 40 秒，整个作业 3 到 3.5 分钟。构建目录 2.6 GB，缓存压缩后约 670 MB。
- 链接器脚本的路径要固定，glibc 版本从环境变量 `TOOLUP_GLIBC` 读。每个版本配一个脚本，就是每个版本一次完整编译。
- cargo 不知道 `TOOLUP_GLIBC` 变了。换版本时，`relink.sh` 更新宿主 `main.rs` 的修改时间，让 cargo 重新链接。第一版脚本按文件名删除可执行文件，没有生效，四个版本得到的是同一个文件。工作流现在打印每个文件的 SHA-256。
- C 代码（QuickJS、Oniguruma、zstd、ring）仍由系统的 gcc 对着运行器的 glibc 头文件编译，只有最后的链接走 zig。以后某个依赖用到新头文件才有的符号，链接会报错。备选做法是和 musl 版一样用 `cargo zigbuild --target <架构>-unknown-linux-gnu.2.17`，让 zig 也编译 C 代码，没有试。
- 对着旧版 glibc 链接的文件比直接打包的小 22 到 25 MB，原因没有查。

**musl 版：对 NSH 生成的工作区直接跑 cargo。** [musl.sh](tui-linux/musl.sh) 先要一次正常的 `nsh package`，它生成宿主的 Cargo 工作区（`.nsh/rust-describe/tui`）和包里的 `nsh/` 目录。然后脚本跑 NSH 那条构建命令的 musl 版：`cargo zigbuild --manifest-path <工作区>/Cargo.toml -p <宿主包名> --release --target <架构>-unknown-linux-musl`，把得到的可执行文件换进包目录的副本。包里的可执行文件就是 cargo 编出的宿主，CI 用 `cmp` 确认两者逐字节相同，所以可以这样换。

- 产物静态链接。编译约 378 个 crate，x64 用了 12.5 分钟，arm64 用了 10.3 分钟。
- 构建目录 5.1 GB（含本机的 glibc 构建），缓存压缩后约 1270 MB。仓库现在有 7 份缓存，共约 6.7 GB，上限是 10 GB。
- NSH 生成的 `tar.gz` 里还是 glibc 版，发布流程要自己重新压缩。NSH 读环境变量 `CARGO` 来找 cargo（源码 `rust_app.rs`），用一个包装脚本也许能让 `nsh package` 直接产出 musl 版，没有试。

### 对设计的影响

- **体积。** macOS 上可执行文件 73 MB，压缩后 24 MB；去掉符号表是 51.6 MB，压缩后 21.5 MB。Linux 上是 80 到 84 MB，压缩后 28 MB。NSH 的 TUI crate 固定带上了编辑器、富文本、语法高亮、图表和终端组件，应用这一侧裁不掉。对一个要装到远程服务器上的终端工具，这个体积偏大。
- **表格会接管 Tab。** 焦点进入 `DataTable` 后，Tab 和方向键在单元格之间移动，按 Escape 才离开。Toolup 的主界面以表格为主，快捷键要按这个行为设计。应用自己的快捷键优先级高于这些默认行为。
- **Rust 侧的同步调用会拖慢首屏。** 原型同步执行 6 次 `--version`。正式实现里，检测要放进异步任务，界面先出来再填数据。
- **Linux 发布包在 GitHub 的运行器上构建，不需要旧发行版的构建机。** 直接打包的可执行文件要求的 glibc 跟着构建机走（Ubuntu 26.04 上 2.43，Ubuntu 24.04 上 2.39），远程开发机常常比这旧。用 zig 对着 glibc 2.17 链接后，同一个包在 CentOS 7 到 Fedora 的 13 个镜像上都能运行。musl 静态构建在 Alpine 上运行，也在这 13 个镜像上运行。决定两个都出（设计稿 D16）：glibc 版给主流发行版，musl 版给 Alpine，安装脚本按系统的 C 库选包。每个架构因此多一次完整编译和一份缓存。没有选只出 musl 版：它少一次构建，但 musl 的内存分配器和域名解析与 glibc 不同，性能和企业网络下的表现没有量过。
- **每个平台各自构建，首次构建慢。** 发布流程要在 macOS、Linux、Windows 的 x64 和 arm64 上各打包一次。NSH 要从源码编译它的全部 crate：首次构建在本机（macOS arm64）约 2.5 分钟，在 GitHub 的 Linux 运行器上 12 到 18 分钟，在 Windows 运行器上 21 到 35 分钟。CI 要缓存构建目录：每个平台约 4 GB，压缩后约 1 GB，GitHub 每个仓库的缓存上限是 10 GB。恢复缓存后，整个作业在 Linux 上约 1.5 分钟，在 Windows 上 3 分钟。
- **测试加 `--release`。** `nsh test --target tui` 默认再编译一遍调试版宿主。加上 `--release`，它复用打包时编译的宿主：Linux 运行器上这一步从 20 多分钟降到 6 到 9 分钟，本机在打包之后跑只要 15 秒。
- **每次运行留一个日志文件。** 宿主在系统临时目录写 `nsh-tui-host-<进程号>.log`，原型的两次运行留下两个空文件。正式版要指定日志位置并清理。

### 没有覆盖

- Windows 控制台里的画面。CI 只确认了程序能启动并保持运行。Windows arm64 没有跑。
- 旧 glibc 和 musl 上只跑了启动、一次按键和退出。联网（TLS、域名解析）和性能没有验证。zig 和 cargo-zigbuild 的版本没有固定。
- 真实的终端模拟器（Terminal.app、iTerm2、Windows Terminal）和 SSH 会话。
- 中文和其他宽字符的显示。
- 应用怎样读取命令行参数。`toolup list --json` 这类子命令要和 TUI 共用一个可执行文件，文档说宿主把命令行留给应用，没有验证。

## 3. WinGet 读取

两个原型。[probe.ps1](winget-read/probe.ps1) 是探测脚本，比较五种读取方式。[winget-com](winget-com) 是 Rust 程序，用选定的方式（COM 接口）列出已安装的包。两者都只读：不安装东西，不改源，不接受任何协议。

### 探测脚本

GitHub Actions 在两台运行器上各用 Windows PowerShell 5.1 和 PowerShell 7.6 运行了它。运行前，工作流在运行器上装了 `Microsoft.WinGet.Client` 模块 1.29.380。

| 读取方式 | Windows 11 arm64（winget 1.29.380） | Windows Server 2025 x64（winget 1.11.510） |
|---|---|---|
| `winget list` 的表格 | 失败，退出码 `0x8A150046`：还没有接受 `msstore` 源的协议 | 同样失败，输出里还混着源更新的进度条 |
| `winget list --output json` | 没有这个参数 | 没有这个参数 |
| `winget export` | 被同一个协议挡住，导出 0 个包 | 同左 |
| 模块的 `Get-WinGetPackage` | 两种 PowerShell 都成功：105 个包，48 个有来源，24 个有更新。5.1 用 7.6 秒，7.6 用 1.2 秒 | 两种 PowerShell 都失败，错误 `0x800706BA`（RPC 服务器不可用） |
| 按类 ID 创建 COM 对象 | 成功 | 成功 |

`Get-WinGetPackage` 返回的字段：`Id`、`Name`、`InstalledVersion`、`Source`、`IsUpdateAvailable`、`AvailableVersions`。没有来源的程序，`Id` 形如 `ARP\Machine\Arm64\Mozilla Firefox`。

表里最后一行只创建了对象，没有调用它。Rust 原型说明这不够：对象创建成功之后，还要拿得到它的接口。

从探测得到的结论：

- **不解析命令行输出。** `winget list` 没有 JSON 输出，新机器上会被源协议挡住，输出里还有进度条。
- **模块对 PowerShell 版本的要求有了答案。** 1.29.380 在 Windows PowerShell 5.1 和 PowerShell 7.6 上都能用。
- **模块不能当主路径。** 它要先从 PowerShell Gallery 安装，而且在 Windows Server 那台运行器上直接失败。那台机器的 winget 是 1.11.510，模块是 1.29.380，版本差距可能是原因，没有验证。
- **走 COM 接口。** 模块是 COM 接口 `Microsoft.Management.Deployment` 的封装。Toolup 的 Rust 核心直接调用这个接口，就不依赖 PowerShell 和模块。

### 用 Rust 调用 COM 接口

[winget-com](winget-com) 按类 ID 向 COM 要 WinGet 的 `PackageManager`，列出源和已安装的包，写出一份 JSON 报告。[工作流](../.github/workflows/winget-com.yml) 在同样两台运行器上编译并运行它。

做法：

- **绑定是生成的。** [gen.sh](winget-com/gen.sh) 用 `windows-bindgen` 0.103 从 WinGet 的元数据文件 `Microsoft.Management.Deployment.winmd` 生成 [bindings.rs](../crates/toolup-core/src/winget/bindings.rs)，约 7800 行。这份绑定后来搬进了核心，原型和核心共用它。元数据文件来自微软的 NuGet 包 `Microsoft.WindowsPackageManager.ComInterop` 1.29.380（MIT 许可），脚本校验包的 SHA-256。工作流每次重新生成一遍，和提交的版本比对。crates.io 上没有现成的 WinGet 绑定。
- **依赖小。** 调用接口只需要 `windows-core`、`windows-collections`、`windows-future`、`windows-reference`、`windows-time`（都是 0.101），没有用体积大的 `windows` crate。`windows-sys` 只服务于下面"普通权限"那一项试验。Release 构建在运行器上用 26 到 48 秒。
- **调用顺序。** `CoCreateInstance` 创建 `PackageManager`，取本地目录或组合目录，`Connect`，再用不带条件的 `FindPackages` 列出全部包。

结果（2026-12-09）：

| | Windows 11 arm64（winget 1.29.380） | Windows Server 2025 x64（winget 1.11.510） |
|---|---|---|
| 运行器的初始状态 | 创建对象失败：`0x80040154`（类未注册） | 创建对象成功 |
| 程序旁边没有元数据文件 | 没有走到这一步 | 取接口失败：`0x80073D54`，Windows 找不到接口的代理 |
| 补上这两样之后 | 成功 | 成功 |
| 创建对象 | 第一次 491 毫秒，之后 146 毫秒 | 第一次 469 毫秒，之后 141 到 171 毫秒 |
| 只读本地目录 | 108 个包，0.9 到 1.3 秒 | 68 个包，0.7 到 0.8 秒 |
| 对照 `winget` 源 | 104 个包，48 个有来源，24 个有更新。第一次 5.2 秒，之后 0.7 秒 | 68 个包，50 个有来源，22 个有更新。第一次 5.5 秒，之后 0.9 秒 |
| 只问源里记录的安装信息（离线） | 108 个包，0 个有来源，0.5 秒 | 68 个包，0 个有来源，0.6 秒 |
| `PackageManager.Version` | `1.29.380` | 失败：`0x80004002`，1.11 没有这个接口 |
| 对照全部源，不接受协议 | 连接返回"协议未接受"，约 20 毫秒 | 同左，30 到 90 毫秒 |
| 以管理员权限运行 | 成功 | 成功 |
| 以普通权限运行 | 成功 | 成功 |

Windows 11 上"48 个有来源、24 个有更新"和探测脚本里 PowerShell 模块读到的一致。相邻两次运行的包数会差 1（104 和 105，67 和 68），原因没有查。

对照 `winget` 源之后，每个包有源里的 ID（`7zip.7zip`、`Git.Git`）、名称、已安装的版本、源里的最新版本、是否有更新。只读本地目录时，ID 形如 `ARP\Machine\X64\Git_is1`，没有来源和可用版本。

### 两样必须补上的东西

1. **元数据文件要放在程序旁边。** WinGet 的服务跑在另一个进程里，调用它的接口要经过代理。WinGet 源码仓库里的安装包清单没有为这些接口注册代理，Windows 靠 `Microsoft.Management.Deployment.winmd` 生成它们。实测 Windows 在程序所在的目录里找这个文件。没有这个文件，对象能创建，取 `PackageManager` 接口时报 `0x80073D54`；把文件放到可执行文件旁边就好了。文件 64 KB，MIT 许可。
2. **App Installer 要为当前用户注册完。** Windows 11 那台运行器上，`Get-AppxPackage` 显示 App Installer 1.29.379 已安装、状态正常，可是用户的别名目录里没有 `winget.exe`，创建对象报 `0x80040154`。等 3 分半钟也没有变化。运行微软文档给的修复命令 `Add-AppxPackage -RegisterByFamilyName -MainPackage Microsoft.DesktopAppInstaller_8wekyb3d8bbwe`（25 秒）之后，两样都正常。

探测脚本当时记下"Windows PowerShell 5.1 找不到 `winget`，PowerShell 7 能找到"，是第 2 条的同一个问题，和 PowerShell 的版本无关：5.1 的探测排在前面，它查 `winget` 时注册还没完成；轮到 PowerShell 7 时别名已经出现。中间成功过的只有 PowerShell 模块的调用，是不是它完成了注册，没有验证。

### 对设计的影响

- **Windows 上用 COM 接口读取。** 列出 100 个左右的包不到 1.5 秒。带来源和更新的对照，第一次约 5 秒（WinGet 要打开源的索引），之后不到 1 秒。
- **分两步读。** 先读本地目录，快，不联网，得到"装了什么"。再对照 `winget` 源，得到源里的 ID 和更新。离线模式对不上来源，不用它。
- **发布包带上 `Microsoft.Management.Deployment.winmd`**，放在 `toolup.exe` 旁边。
- **两种失败分开处理。** `0x80040154`：App Installer 没有注册完，Toolup 给出修复命令，或者经用户同意后代为运行。`0x80073D54`：缺元数据文件，Toolup 自己的安装不完整。
- **核心数据只用接口第一版的成员。** winget 1.11 上它们都能用。`Version` 这类后来加的成员在旧版上返回 `0x80004002`，Toolup 把它们当作可选。
- **源协议要自己把关。** COM 接口默认把源的协议当作已接受：`AcceptSourceAgreements` 在两台机器上读到的都是 `true`，WinGet 的源码里默认值也是 `true`。PowerShell 模块 1.29.380 没有改这个默认值，所以它读取时不提示，上一版文档写的"模块读取时没有要求接受源协议"应当这样理解。Toolup 对每个源先设成 `false`。`winget` 源没有协议，照常连接。`msstore` 源有一条协议（Terms of Transaction），连接返回"协议未接受"。v1 的配方只用 `winget` 源；要用 `msstore` 时，Toolup 把 `SourceAgreements` 给出的条款展示给用户，用户接受后再设成 `true`。
- **管理员权限在这两台机器上没有造成问题。** 运行器的每一步都以管理员权限运行。原型还用一个受限令牌（管理员组只用于拒绝，完整性级别为中）起子进程再跑一遍，结果相同。

### 没有覆盖

- 开着 UAC 的开发机上"以管理员身份运行"的进程。两台运行器上，UAC 没有拆分管理员的令牌，进程一直带着完整的管理员权限。微软自己的客户端在这种进程里遇到"类未注册"时会改走另一条通道（手动激活），说明直接创建对象在那里可能失败。原型里的受限令牌子进程是一个候选办法，没有在会失败的机器上试过。
- 真实的 Windows 11 x64 开发机。GitHub 的运行器是服务器系统或 arm64，预装软件和普通开发机不同。
- 非英文系统。两台运行器的界面语言都是 en-US。
- 安装、更新和卸载。原型只读。
- NSH 打包的应用能不能把元数据文件放在可执行文件旁边。
- 相邻两次运行包数差 1 的原因。
