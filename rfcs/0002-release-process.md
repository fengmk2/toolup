# RFC 0002：Toolup 的版本发布流程，从 0.1.0 开始

- 状态：草稿，待讨论
- 日期：2026-12-11
- 关联：[product-design.md](../product-design.md) 的 8.8 节（TUI 的交付方式）、8.9 节、决策 D16，第 11 节里待定的仓库位置和 Windows 代码签名证书；[prototypes/README.md](../prototypes/README.md) 第 2 节（TUI 打包）；[RFC 0001](0001-catalog-publish-to-npm.md)（目录的发布）

## 结论

发布和目录一样由人触发。维护者在 GitHub 上运行 `release` 工作流，填入版本号。工作流先核对版本号，然后在三个平台上打包，签名并公证 macOS 的包，生成校验文件和签过名的更新清单，建一个草稿 Release，再在干净的机器上把它装一遍。维护者看过草稿后手动点"发布"，这一步之后用户才看得到新版本。发布之后，另一个工作流把新版本写进本仓库里的 Homebrew formula、cask 和 Scoop manifest。

已定（2026-12-11）：

- 0.1.0 发全部平台：macOS、Linux、Windows，窗口版和终端版都发。
- Homebrew tap 放在本仓库，不提交到 homebrew-core。
- 0.1.0 带自更新，窗口版和终端版都带。
- 仓库公开，2026-12-11 已公开。公开前用 gitleaks 扫过 44 个提交，没有发现密钥。
- 应用 id 是 `com.fengmk2.toolup`。发布之后，自更新、设置目录和系统都按它认这个应用，不再改。
- 暂不加入苹果开发者计划：macOS 的包只有 ad hoc 签名，不公证。用户从 GitHub 下载，不走 App Store。后果见"签名和公证"。

还要你定的事：

1. **Windows 签不签名。** 建议 0.1.0 不签，理由见"签名和公证"。
2. **Scoop bucket 也放在本仓库**，和 tap 一样。建议放，见"发布之后"。

发布流程的第一次演练是 0.0.1：`scripts/version.sh` 一次改好所有版本号，`release.yml` 调用 `package.yml` 打包，再建草稿 Release。0.0.1 只有窗口版，不签名，没有自更新和安装脚本。

"全平台的阻碍"一节列出了发布前要补的功能，其中 Windows 和 Linux 的几项是开发工作，不只是发布流程的事。

## 现状

和发布有关的事实，都在 2026-12-11 核对过：

- 版本号在三处，都是 `0.0.0`：`app/nsh.json`（还有 `"build": 1`）、`crates/toolup-core/Cargo.toml`、`app/ext/toolup-native/Cargo.toml`。crates.io 上的 `toolup` 是 0.0.1 占位包。
- 应用 id 原来是 `com.example.toolup`，已改成 `com.fengmk2.toolup`。没有应用图标。`CHANGELOG.md` 随 0.0.1 加上。应用界面里不显示自己的版本号。终端宿主不处理命令行参数，`toolup --version` 不存在。
- 打包：终端版的打包原型在三个平台跑过，Linux 上验证了 zig 对着 glibc 2.17 链接和 musl 静态构建，14 个发行版的镜像都能启动（`prototypes/README.md` 第 2 节）。窗口版由 `package.yml` 在 CI 里打包，三个平台都打出了包。macOS 的窗口打开正常；Linux 的窗口第一次只有 390 宽，Windows 的作业启动了安装包而不是应用，两处修复后还没在 CI 上跑过。
- 功能：macOS 上窗口版和终端版都能扫描、检查更新、执行任务。Linux 和 Windows 上，CI 用真实的核心扫描过运行器，应用没有在这两个平台上执行过安装、更新、卸载任务。
- Windows 上目录的 14 个工具里：bat、fd、gh、jq、ripgrep 走 WinGet，核心没有实现 WinGet，任务规划会拒绝（`Refusal::SourceNotReady`）；git、node、rustup 没有不需要管理员权限的装法；剩下 6 个走脚本、cargo、npm 或 uv。
- 自更新没有实现，`app/nsh.json` 里没有 `updater`。
- 仓库 2026-12-11 起公开，账号是 GitHub Free。私有时，这个月的运行用完了 2000 分钟的免费额度，作业被拦下；公开仓库用标准运行器不计分钟，环境保护规则和构建证明也能用了。

## 全平台的阻碍

**不解决就发不了：**

| 阻碍 | 平台 | 要做的事 |
|---|---|---|
| 自更新没做 | 全部 | 生成更新清单的密钥，见"自更新" |
| 窗口版的窗口没验证 | Linux、Windows | `package.yml` 的修复在 CI 上跑通，看截图 |
| WinGet 没实现，5 个工具装不了 | Windows | 在核心里实现 WinGet 的安装、更新、卸载 |
| 应用没在 Linux、Windows 上执行过任务 | Linux、Windows | 在运行器上用临时的用户目录，真实执行每种渠道的安装、更新、卸载 |

**能发，但有代价：**

- Windows 的程序和安装包不签名，从浏览器下载后运行时，SmartScreen 会拦下，要点"更多信息"再点"仍要运行"。安装脚本和 Scoop 下载的文件会不会被拦，要在演练时看。
- Linux 窗口版要求 GTK 4.14 以上：Ubuntu 24.04 起、Debian 13、Fedora 40 起能用；Ubuntu 22.04（GTK 4.6）、Debian 12（GTK 4.8）用不了，那里的用户只能用终端版。NSH 的 AppImage 会不会把 GTK 一起打包进去，没查到，要在第一次打包时看。
- Windows 控制台里终端版的画面没有看过，CI 只确认了程序能启动并保持运行。Windows arm64 上什么都没跑过。
- macOS 终端版的 x86_64 包要在 `macos-15-intel` 运行器上构建。GitHub 说这是最后一个 x86_64 的 macOS 运行器，2027 年秋天随 macOS 15 镜像退役，之后要换成交叉编译。

## 0.1.0 的范围

| 平台 | 窗口版 | 终端版 |
|---|---|---|
| macOS | 一个 universal 包（Apple 芯片和 Intel） | arm64、x86_64 |
| Linux | x86_64、aarch64，要求 GTK 4.14 和 glibc 2.39 | x86_64、aarch64，各有 glibc 2.17 版和 musl 版 |
| Windows | x86_64、aarch64 | x86_64、aarch64 |

Linux 窗口版在 `ubuntu-24.04` 上构建，跟着它要求 glibc 2.39。`ubuntu-latest` 现在是 26.04，在它上面构建会要求 glibc 2.43。窗口版链接系统的 GTK，原型里给终端版用的 zig 链接办法没有在窗口版上试过。

建议在发布说明里把 Linux 和 Windows 标成"预览"，直到这两个平台上的任务在真实用户机器上跑过一轮。

## 版本号

- 用 SemVer，标签写成 `v0.1.0`。1.0 之前，次版本号的升级可以带不兼容的改动。
- 三处版本号保持一致，`app/nsh.json` 的 `build` 每次发布加一。NSH 用 `build` 判断签名包的新旧。加一个脚本一次改三处，CI 检查三处一致。
- 目录的版本照旧，用发布时刻（RFC 0001）。应用和目录各自发布，两者的兼容靠工具文件里的 `format` 字段：格式更新的文件，旧应用会退回它自带的那份。
- crates.io 上的 `toolup` 保持 0.0.1 占位，不随应用发布。

## 发布文件

文件名按 `nsh update-manifest` 要求的 `<名字>-<版本>-<系统>-<架构>.<扩展名>`。窗口版叫 `Toolup`，终端版叫 `toolup-tui`，musl 版叫 `toolup-tui-musl`。不用 `Toolup` 和 `toolup` 区分两者：Windows 和 macOS 的文件系统默认不分大小写，两个文件下到同一个目录会互相覆盖。

| 文件 | 内容 |
|---|---|
| `Toolup-0.1.0-macos-universal.zip` | 签过名、公证过、钉上公证票据的 `.app` |
| `Toolup-0.1.0-linux-{x86_64,aarch64}.tar.gz` | Linux 窗口版：可执行文件、包、`.desktop` 文件 |
| `Toolup-0.1.0-windows-{x86_64,aarch64}.zip` | Windows 窗口版：`Toolup.exe` 和包 |
| `Toolup-0.1.0-windows-{x86_64,aarch64}-setup.exe` | Windows 窗口版的安装包：Inno Setup 编译，装到 `%LOCALAPPDATA%\Programs\`，不要管理员权限 |
| `toolup-tui-0.1.0-macos-{aarch64,x86_64}.tar.gz` | macOS 终端版，签过名、公证过 |
| `toolup-tui-0.1.0-linux-{x86_64,aarch64}.tar.gz` | Linux 终端版，glibc 2.17 |
| `toolup-tui-musl-0.1.0-linux-{x86_64,aarch64}.tar.gz` | Linux 终端版，musl 静态链接 |
| `toolup-tui-0.1.0-windows-{x86_64,aarch64}.zip` | Windows 终端版。NSH 产出的是 `tar.gz`，工作流重新压成 zip |
| `latest.json`、`latest-tui.json`、`latest-tui-musl.json`，各带一个 `.sig` | 三份更新清单和它们的签名 |
| `notes.md`、`notes.zh.md` | 更新提示里显示的说明 |
| `SHA256SUMS` | 上面每个文件的 SHA-256 |
| `install.sh`、`install.ps1` | 安装脚本 |

三份清单分开，是因为 NSH 的更新清单按 `<系统>-<架构>` 给每台机器挑文件（比如 `linux-x86_64`），一个键只能对应一个文件。窗口版、glibc 终端版、musl 终端版放进同一份清单会撞键。

`universal` 的 zip 能不能同时对应 `macos-aarch64` 和 `macos-x86_64` 两个键，要在第一次生成清单时验证。不能的话，把同一个 zip 以两个架构的名字各上传一份。

## 签名和公证

**macOS，现在的做法：不签名。** 包里只有 NSH 加的 ad hoc 签名。Apple 芯片要求程序至少有 ad hoc 签名，所以能运行。会不会被 Gatekeeper 拦，看文件有没有隔离属性：

- 浏览器下载的 zip 带隔离属性，解压出的 `.app` 第一次打开会被拦下。macOS 15 起要到"系统设置 → 隐私与安全性"里点"仍要打开"，或者运行 `xattr -dr com.apple.quarantine /Applications/Toolup.app`。发布说明里写明这一步。
- `curl` 下载的文件没有隔离属性。`install.sh` 装的终端版和 `install.sh --app` 装的窗口版不会被拦，应用自更新下载的新版本也不会。
- Homebrew 给 cask 下载的应用加隔离属性，5.0 又去掉了 `--no-quarantine`，所以 cask 装的窗口版第一次打开同样会被拦。不签名时窗口版先不发 cask，用 `install.sh --app`。formula 装的终端版不受影响。

**macOS，以后签名时。** 加入 Apple Developer Program（每年 99 美元），拿到 Developer ID Application 证书。工作流做四步：

1. `nsh package --target macos --arch universal --sign "Developer ID Application: …"`。
2. 用 `xcrun notarytool submit --wait` 提交公证，凭据是 App Store Connect 的 API 密钥。
3. 用 `xcrun stapler staple` 把公证票据钉到 `.app` 上，没有网络的机器也能离线验证。
4. 用 `codesign --verify --deep --strict` 和 `spctl --assess` 检查结果。

公证要求签名开启 hardened runtime 并带时间戳。NSH 的签名代码在 `nsh` 命令里，没有看到它的参数，要在第一次打包时验证；不满足时，工作流自己用 `codesign` 重签。终端版的可执行文件也用同一张证书签名，打成 zip 提交公证。

不签名的后果：macOS 15 起，被拦下的应用不能再按住 Control 键打开，用户要去"系统设置 → 隐私与安全性"里放行。Homebrew 5.0 去掉了 `--no-quarantine`，并宣布从 2026-09-01 起停用过不了 Gatekeeper 检查的 cask（见参考）。这一条对本仓库里的 tap 同样适用。

**Windows。** 建议 0.1.0 不签。可选的做法：

- Azure Artifact Signing：每月 9.99 美元，但个人开发者只限美国和加拿大，组织的范围大一些。
- OV 证书：个人能买，私钥要放在硬件令牌或 CA 的云签名服务里，CI 里签名只能用后者。

不签的代价见"全平台的阻碍"。以后签了，`app/nsh.json` 的 `build` 照常加一，已装的用户经自更新拿到签过名的版本。

**Linux。** 系统没有统一的签名机制。用户可以用 `SHA256SUMS` 校验下载的文件。仓库公开后，工作流用 `actions/attest-build-provenance` 生成构建证明，用户可以用 `gh attestation verify` 核对文件出自这个仓库的这次构建。GitHub Free 计划只在公开仓库上提供构建证明。

**更新清单的密钥。** 用 `nsh keygen toolup-updater` 生成 Ed25519 密钥对。公钥写进 `app/nsh.json` 的 `updater.publicKey`，私钥放进 GitHub 环境的 secret，另外离线备份一份。私钥丢了，已装的应用就认不出新清单，用户只能手动重装。

工作流用到的 secret 都放在只允许 `main` 的 GitHub 环境 `release` 里：

- Developer ID 证书（`.p12`）和它的密码
- App Store Connect API 密钥（`.p8`）、密钥 id、issuer id
- 更新清单的私钥

更新 tap 和 bucket 不需要额外的令牌，它们在本仓库里，工作流用自己的 `GITHUB_TOKEN` 提交。

## 发布流程

### 1. 发布 PR

- 用脚本把三处版本号改成 `0.1.0`，`build` 加一。
- `CHANGELOG.md` 加上 `## 0.1.0 - 2026-12-xx` 一节，用英文写。中文的更新说明写在 `release-notes/0.1.0.zh.md`。更新提示按系统语言显示其中一份。
- CI 通过后合并到 `main`。

### 2. 构建（人触发 `release.yml`，填版本号）

工作流在环境 `release` 里运行，只接受 `main`。先检查：

- 三处版本号都是填入的版本；
- `CHANGELOG.md` 有这一节；
- 标签 `v0.1.0` 还不存在。

任何一项不过，就什么都不建。然后并行打包：

| 作业 | 运行器 | 做什么 |
|---|---|---|
| macOS 窗口版 | `macos-latest`（arm64） | `--arch universal` 打包，签名，公证，钉票据，压成 zip |
| macOS 终端版 arm64 | `macos-latest` | `nsh package --target tui`，签名，公证 |
| macOS 终端版 x86_64 | `macos-15-intel` | 同上。`nsh package --target tui` 只为本机构建 |
| Linux 窗口版 | `ubuntu-24.04`、`ubuntu-24.04-arm` | 装 `libgtk-4-dev`，`nsh package --target linux` |
| Linux 终端版 | `ubuntu-latest`、`ubuntu-24.04-arm` | 原型的 `relink.sh`（glibc 2.17）和 `musl.sh` |
| Windows 窗口版和终端版 | `windows-latest`、`windows-11-arm` | `nsh package --target windows` 和 `--target tui`。机器上有 Inno Setup 6 时，`nsh package` 还写出 `Toolup.iss` 并编译成 `Toolup-setup.exe`（`PrivilegesRequired=lowest`）。`windows-latest` 预装了 Inno Setup，`windows-11-arm` 有没有要看 |

原型里，首次构建在 Linux 上 12 到 18 分钟，在 Windows 上 21 到 35 分钟；恢复缓存后，Linux 1.5 到 3.5 分钟，Windows 3 分钟。每个平台的构建目录压缩后约 1 GB，GitHub 每个仓库的缓存上限是 10 GB，作业多了要挑着缓存。

### 3. 草稿和冒烟测试

- 汇总所有文件，写出 `SHA256SUMS`。
- 运行三次 `nsh update-manifest --key … --notes notes.md --notes zh=notes.zh.md --base-url https://github.com/<仓库>/releases/download/v0.1.0 --out <清单>`，每次传入一组文件，生成三份清单和签名。`--base-url` 指向这次发布自己的地址，以后的发布挪不动它。
- 仓库公开时生成构建证明。
- 用 `gh release create v0.1.0 --draft --target <提交>` 建草稿，上传全部文件。正文取自 CHANGELOG 的这一节。
- 冒烟测试，从草稿下载：
  - 每个平台用安装脚本装终端版，启动后在 tmux（Windows 上是控制台）里看首屏、按键、退出。Linux 在几个发行版容器里各装一遍，用原型的 `ci-run.sh`。
  - 每个平台启动一次窗口版，确认进程活着，截一张图存进作业的产物。Linux 用 xvfb。
  - macOS 上对窗口版跑 `spctl --assess` 和 `xcrun stapler validate`。

草稿对用户不可见，`releases/latest` 也不指向草稿。到这里出了问题，删掉草稿和标签，修好再跑，什么都没有发出去。

### 4. 发布（人）

维护者在 GitHub 上看过草稿，点"Publish release"。从这一刻起：

- `releases/latest/download/…` 指向新版本；
- 安装脚本装的是它；
- 已装的应用经自更新看得到它。

发出去的版本不删。有问题就发 0.1.1，因为安装脚本、Homebrew、Scoop 和已装的应用都可能已经指向它。

### 5. 发布之后（`release-published.yml`，由发布事件触发）

工作流用发布里的 `SHA256SUMS` 生成下面几个文件，提交到本仓库的 `main`：

| 文件 | 内容 |
|---|---|
| `Formula/toolup.rb` | 终端版：macOS 两个架构，Linux 两个架构的 glibc 版 |
| `Casks/toolup.rb` | macOS 窗口版，写上 `auto_updates true`，应用会自己更新 |
| `bucket/toolup.json` | Windows 终端版，命令 `toolup` |
| `bucket/toolup-app.json` | Windows 窗口版，在开始菜单建快捷方式，不放进 PATH |

提交前用 `brew style` 检查生成的 Ruby 文件。工作流的 `permissions` 给 `contents: write`。用 `GITHUB_TOKEN` 推的提交不会触发 CI。以后给 `main` 加了必须走 PR 的保护，这一步改成开 PR。

用户这样装：

```bash
brew tap <所有者>/toolup https://github.com/<所有者>/toolup
```

```bash
brew install toolup
```

```bash
brew install --cask toolup
```

仓库名不是 `homebrew-` 开头，`brew tap` 要带上仓库地址。同名时，`brew install toolup` 装的是 formula，窗口版要加 `--cask`。Homebrew 会克隆整个仓库，现在的仓库打包后不到 500 KB。

Windows 上：

```powershell
scoop bucket add toolup https://github.com/<所有者>/toolup
scoop install toolup
```

Scoop 在仓库的 `bucket/` 目录里找 manifest。

## 安装脚本

macOS 和 Linux：

```bash
curl -fsSL https://github.com/<所有者>/toolup/releases/latest/download/install.sh | sh
```

1. 判断系统、架构和 C 库（musl 看 `/lib/ld-musl-*`），选包。
2. 下载这个包和 `SHA256SUMS`，核对 SHA-256，对不上就停。
3. 终端版解压到 `~/.local/share/toolup/self/`，把 `~/.local/bin/toolup` 链接过去。目录不带版本号，自更新整个替换它。
4. 加 `--app` 时，Linux 上把窗口版解压到 `~/.local/share/toolup/app/`，把 `.desktop` 文件放进 `~/.local/share/applications/`；macOS 上把 `Toolup.app` 放进 `~/Applications/`。
5. PATH 里没有 `~/.local/bin` 时，打印要加的那一行，不改用户的文件。

Windows：

```powershell
irm https://github.com/<所有者>/toolup/releases/latest/download/install.ps1 | iex
```

它只装终端版：解压到 `%LOCALAPPDATA%\toolup\self\`，把这个目录加进用户的 PATH 并说明改了什么。窗口版用 Release 里的 `-setup.exe` 装，安装包自己建开始菜单的快捷方式和卸载项。

两个脚本都不需要管理员权限，都接受 `TOOLUP_VERSION=0.1.0` 指定版本，再运行一次就是重装。

国内访问 GitHub 下载慢，0.1.0 不处理。以后可以让脚本接受一个下载地址前缀。

## 自更新

0.1.0 里没有的更新能力，0.1.0 的用户拿不到，所以全部在 0.1.0 里做。

**配置。** `app/nsh.json` 加：

```json
"updater": {
  "github": "<所有者>/toolup",
  "publicKey": "…",
  "channels": {
    "tui": "https://github.com/<所有者>/toolup/releases/latest/download/latest-tui.json",
    "tui-musl": "https://github.com/<所有者>/toolup/releases/latest/download/latest-tui-musl.json"
  }
}
```

窗口版读默认的 `latest.json`。终端版在代码里按自己是不是 musl 构建选 `tui` 或 `tui-musl`。NSH 的清单名字只能由代码选，不能由清单里的地址决定，这正合适。`github` 和 `channels` 能否同时配置，要在实现时验证；不能的话，三份清单都放进 `channels`。

**什么时候查。** 启动时和每天一次，与目录的检查一起。设置页显示应用自己的版本号、上次检查的时间，以及"检查更新"按钮。

**怎么更新。** 有新版本时用 NSH 的更新提示问用户，用户同意后下载、核对签名和 SHA-256，再替换：

| 怎么装的 | 怎么更新 |
|---|---|
| 安装脚本、Release 里的 zip 或安装包 | 应用自己替换：macOS 替换整个 `.app`，Linux 替换整个目录，Windows 逐个替换目录里的文件（NSH 的做法，因为 Windows 不让改名正在运行的程序所在的目录） |
| Inno Setup 安装包装的（Windows 窗口版） | 同上。系统"已安装的应用"里卸载项显示的版本号不会跟着变，要等下一次用安装包安装 |
| Homebrew cask（窗口版） | 应用自己替换。cask 写了 `auto_updates true`，Homebrew 不会和它抢 |
| Homebrew formula（终端版） | 不替换，提示 `brew upgrade toolup` |
| Scoop | 不替换，提示 `scoop update toolup` 或 `scoop update toolup-app` |
| 装在用户不能写的位置 | 不替换，给出下载页的链接。NSH 自己会这样处理 |

安装方式看可执行文件的路径：在 Homebrew 的 `Cellar/` 下是 formula，在 `scoop\apps\` 下是 Scoop。

**要验证的。** NSH 0.9.0 的终端宿主编译时带上了更新代码（`nsh-tui-host` 打开 `nsh-platform-tui` 的 `dev` 特性，它包含 `updater`），但终端里的更新提示我们没有用过。发 0.1.0 之前要真实更新一次，做法见"第一次发布前要做的事"。

## 出错时

| 情况 | 处理 |
|---|---|
| 打包或签名失败 | 修好再触发。还没有建草稿 |
| 公证被拒 | `xcrun notarytool log <id>` 看原因，常见的是没开 hardened runtime，或里面的某个可执行文件没签 |
| 草稿的冒烟测试失败 | 删草稿和标签，修好再跑 |
| 发出去的版本有问题 | 发 0.1.1。不删已发布的版本 |
| 发布后更新 tap 的提交失败 | 重跑 `release-published.yml`，它只改那四个文件 |
| Developer ID 证书泄露 | 到苹果后台吊销，换新证书。已发布的版本会被 Gatekeeper 拦下，要用新证书重新发 |
| 更新清单的私钥泄露 | 发一个换了公钥的新版本。已装的旧应用还信任旧公钥，泄露期间别人可以给它们推更新，这套机制挡不住 |

## 第一次发布前要做的事

1. 定下结论里还没定的事。
2. ~~仓库公开前，用 gitleaks 一类工具扫一遍提交历史。~~ 2026-12-11 扫过并公开。所有提交的作者名和邮箱现在都看得见。
3. ~~换掉应用 id~~（已改成 `com.fengmk2.toolup`），加上应用图标，设置页显示版本号。
4. 在核心里实现 WinGet。在 Linux 和 Windows 的运行器上真实执行每种渠道的任务。
5. CI 里给三个平台的窗口版打包，启动一次，截图：工作流是 [package.yml](../.github/workflows/package.yml)。`release.yml` 的打包作业照它写，再加上签名。
6. ~~版本号脚本和 CI 检查，`CHANGELOG.md`。~~ 0.0.1 演练时加上。
7. 生成更新清单的密钥，接上窗口版和终端版的自更新。
8. 写 `release.yml`（0.0.1 演练时已有不签名、只发窗口版的一版）、`release-published.yml`、`install.sh`、`install.ps1`，把原型的 Linux 打包脚本搬进正式目录。配好环境 `release` 和它的 secret。
9. 演练：先发 `0.1.0-rc.1` 和 `0.1.0-rc.2` 两个预发布。预发布不会成为 `latest`，安装脚本和已装的应用都看不到它们。rc.1 打包时把三份清单的地址临时指向 rc.2 的固定地址（`releases/download/v0.1.0-rc.2/…`），每个平台装上 rc.1，看它能不能更新到 rc.2。演练过了再发 0.1.0。

## 顺带发现的一件事

GitHub 的文档说，Free 计划的私有仓库不能用环境的保护规则（必选审批人、部署分支限制）。目录发布用的环境 `catalog` 在 2026-12-11 设了"只允许 `main`"，API 读回来也有这条规则，但在这个计划下它是否生效没有验证。工作流自己还有一道 `if: github.ref == 'refs/heads/main'`，而 npm 那边只核对工作流文件名和环境名。仓库公开后，这条规则肯定生效，还能加必选审批人，这是建议公开的又一个理由。

## 不在范围

- Mac App Store、Microsoft Store、Flathub、homebrew-core、winget-pkgs。
- deb、rpm、AppImage：装 deb 和 rpm 要管理员权限，和 Toolup 不要管理员权限的做法不一致；AppImage 等第一次打包看过再说。
- 命令行模式（`toolup list --json`），它在 v1.1。
- 增量更新：`nsh update-manifest --previous` 可以生成补丁，等有了第二个版本再考虑。
- Toolup 把自己列进目录、由自己管理，以后再说。

## 参考

- `nsh package --help`、`nsh update-manifest --help`（NSH 0.9.0），以及 crate `nsh-updater` 0.9.0 的源码（`lib.rs`、`install.rs`）
- [Removing support for `--no-quarantine` for casks（Homebrew/brew#20755）](https://github.com/Homebrew/brew/issues/20755)
- [Why casks gets deprecated because of gatekeeper check（Homebrew 讨论 #6482）](https://github.com/orgs/Homebrew/discussions/6482)
- [What Homebrew 5.0.0 means for your Mac fleet](https://workbrew.com/blog/homebrew-5-0-0)
- [Code signing options for Windows app developers（Microsoft）](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)
- [Using artifact attestations to establish provenance for builds（GitHub）](https://docs.github.com/actions/security-guides/using-artifact-attestations-to-establish-provenance-for-builds)
- [GitHub Actions: macOS 13 runner image is closing down](https://github.blog/changelog/2025-09-19-github-actions-macos-13-runner-image-is-closing-down/)
- [Deployments and environments（GitHub）](https://docs.github.com/actions/reference/deployments-and-environments)
