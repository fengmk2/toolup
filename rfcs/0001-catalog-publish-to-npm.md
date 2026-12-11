# RFC 0001：用 GitHub Actions 人工触发，把目录发布到 npm

- 状态：已接受，已实现（2026-12-11）。第一个目录已发布（`2026.1211.218`），应用还没有打开取包的开关，见“第一次上线要做的事”
- 日期：2026-12-11
- 关联：[product-design.md](../product-design.md) 的 7.5 节、决策 D13，以及第 11 节里待定的下发地址、根密钥和目录包标识

## 结论

可行，我们不需要持有任何密钥。目录的发布由人在 GitHub 上手动触发一个 Actions 工作流，工作流用 npm trusted publishing 把 `catalog/tools/` 发布成一个 npm 包。合并到 `main` 不触发发布。应用从 npm 官方源或 npmmirror 取包，核对下载的文件和源给出的 `integrity` 一致。

动手前要对齐三件事：

1. 信任根从"我们的根密钥"换成"npm 上的这个包，加上应用所问的源"。能往这个包发版本的人，就能改用户看到的安装命令。包名相当于以前的根公钥：包丢了，只能发新版应用换包名。
2. 什么时候发、发哪一批改动由人定。有仓库写权限的人都能触发，GitHub 账号被盗时它拦不住，见"发布前的批准"。
3. 设计文档 7.5 节的两级密钥、证书、吊销列表和 `catalog.nshpkg` 都去掉，已实现的验签代码也去掉。

## 为什么不签名，也不验签

目录里是要在用户机器上执行的命令，所以要说清楚应用信任谁。比较过三种做法：

| 威胁 | 自己签名 | 验 npm 的 registry 签名 | 只核对 `integrity`（选定） |
|---|---|---|---|
| 官方源到应用的路上被改 | 防得住 | 防得住 | 防得住，靠 HTTPS |
| 镜像改内容 | 防得住 | 防得住 | 官方源答了就防得住，官方源连不上时防不住 |
| GitHub 仓库或工作流被攻破 | 防不住，发布密钥就在工作流里 | 防不住 | 防不住 |
| npm 账号被盗，或 npm 自己出事 | 防得住 | 防不住 | 防不住 |

自己签名的代价：一把长期密钥放在 CI 里（trusted publishing 要消灭的正是这种密钥）、根密钥的离线保管、证书的定期续签、一套吊销机制，以及对 `nsh-package` 格式的依赖。

验 npm 签名的代价：应用内置 npm 的公钥，npm 换公钥后旧版应用收不到新目录，不透传签名的自建镜像会被拒收。

选第三种的理由：

- 直接问官方源时，HTTPS 已经证明对面是 npm。
- 会从镜像取目录的，只有打开了镜像开关的用户。他们本来就让镜像给自己装 npm 包，已经信任镜像能在自己的机器上执行代码。
- `npm install` 自己也不验这个签名，只核对 tarball 的 `integrity`。npm 的文档把验签写成装完之后单独运行的 `npm audit signatures`。本机的 npm 11.21.3 里，打开验签选项的只有这条命令的代码。
- 镜像开关开着时应用先问官方源。官方源答了，就以它给的版本和 `integrity` 为准，镜像只提供文件。官方源没有回答时才用镜像的回答。

放弃的是一种情况：官方源连不上，同时镜像被攻破。这时镜像用户会拿到伪造的目录。确认框仍然显示将要执行的完整命令。官方源恢复回答后，应用把镜像给的那份和官方的版本、`integrity` 对一次，不一致就丢掉。

npm 账号这一行由 npm 账号的 2FA 和禁用 token 来守。

## 设计

### 包名

包名定为 `toolup-catalog`，不带 scope（2026-12-11 确认）。

2026-12-11 在 npm 官方源上查到的情况：

| 名字 | 状态 |
|---|---|
| `toolup-catalog` | 没有人用 |
| `@toolup/catalog` | 包不存在，但 `@toolup` 这个 scope 已经有主：`@toolup/cli` 0.0.0，2026-07-06 由账号 `ax-at` 发布，是个空包 |
| `toolup` | 2016 年有人发过 6 个版本，2019 年全部撤下。记录还在，没有可安装的版本 |

理由：

- 包名是信任根，内置在应用里，改名要发新版应用。要选一个现在就能拿到、以后不用动的名字。
- `@toolup/catalog` 读起来最顺，但 scope 在别人手里。
- 自建一个 scope 要先定组织名，而项目的 GitHub 组织和域名都还没定。组织定下来后，新的包可以放进它的 scope，目录包不用跟着搬。
- 应用只认内置的包名，旁边出现相似的名字骗不到应用。带不带 scope 在这一点上没有差别。

包的其余约定：

- 只用 `latest` 这一个 dist-tag。
- `package.json` 只有 `name`、`version`、`description`、`license`、`files`，没有 `main`、`bin`、`scripts` 和依赖。
- 带一个 `README.md`，说明这是 Toolup 应用读取的数据，不是给人安装或引用的库。
- 以后格式有不兼容的大改，发成新包 `toolup-catalog-2`，旧包继续给旧版应用更新。
- `repository` 字段等仓库公开时再加。现在加会把私有仓库的地址公开出去。
- 许可证用 MIT，整个仓库相同。仓库根目录有 `LICENSE`，核心库和桥接模块的 `Cargo.toml` 有 `license` 字段。

### npm 包里放什么

| 文件 | 内容 |
|---|---|
| `package.json` | 包名、版本、许可证。没有脚本，没有依赖 |
| `README.md` | 一段说明：这是 Toolup 应用读取的数据 |
| `tools/*.toml` | 工具文件，和 `catalog/tools/` 里的相同 |
| `CHANGELOG.md` | 目录的变更记录，发布时由提交记录生成 |
| `LICENSE` | MIT 许可证，和仓库根目录的相同 |

npm 版本号是发布那一刻的时间，见"版本号"。

### 应用怎么取和验

1. 请求 `{registry}/{包名}/latest`，得到 `name`、`version` 和 `dist.integrity`。`name` 必须是应用内置的包名。
2. 版本必须是 `年.月日.时分` 的形式，换算出的 N 比手上的目录高。否则结束，每天一次的检查只有这一个小请求。两种版本算检查失败：日期晚于当前时间一天以上的，和低于官方源确认过的最高版本的。前一种不拦的话，一个写着未来日期的版本会把之后真正的目录都挡在外面。
3. 下载 `{registry}/{包名}/-/{包名}-{版本}.tgz`。地址由应用自己拼，文件上限 8 MiB，解开后上限 32 MiB。算出 sha512，和 `integrity` 比对，只认 `sha512-` 开头的值。
4. 解包读 `package/tools/*.toml`。读不懂的文件用内置的同名文件，一个都读不了就拒收。
5. 保存 tarball、版本和 `integrity`，记录已接受的最高 N。每次启动重新核对保存的 tarball，不通过就用内置目录。

`catalog/catalog.toml` 里有两项：`package` 是包名，`published` 说这个包是否已经在 npm 上。`published = false` 的构建不发任何请求。这个开关在第一次发布之后才打开：应用去问一个没有主人的包名，谁先注册谁就能给它发目录。

问哪个源，跟着设置里已有的 npm 镜像开关：

- 开关关着：只问 `registry.npmjs.org`。连不上时不改问镜像，设置页显示原因，并提示可以打开镜像。
- 开关开着：先问官方源的 `latest`。官方源答了，版本和 `integrity` 都以它的为准，镜像只提供文件：包先从 npmmirror 下，镜像上还没有这个版本或文件对不上时从官方源下。官方源没有回答时再问 npmmirror 的 `latest`，用它的回答。

这样有两个用处：镜像停在旧版本上时应用照样拿到新目录，镜像给的文件有官方的 `integrity` 管着。

靠镜像的回答收下的目录记为“未确认”，不计入防回滚的最高版本。官方源下一次回答时分三种情况：

| 官方源的 `latest` 和手上这份相比 | 结果 |
|---|---|
| 版本和 `integrity` 都相同 | 转为确认，来源记为官方源 |
| 不同，手上这份的版本不低于官方的 | 丢掉手上这份。镜像是官方源的拷贝，不该有官方源没有的版本 |
| 官方的版本更高 | 手上这份接着用，照常换成官方的新版本 |

设置里的 `catalog.url` 含义改为“一个 npm 源的地址”，给内网自建镜像的人用。填了它，应用只问这一个源，并信任它返回的数据。

2026-12-11 的实测：

- 两个源对 `@babel/core/latest` 返回相同的 `integrity`。
- 自己拼的 tarball 地址在官方源直接返回 200，在 npmmirror 跳转一次到它的 CDN。
- renovate 在 npmmirror 上的 `latest` 是 45.20.7，官方源是 45.28.0，后者已发布 3 小时。

### 应用端代码改动

- 去掉：`delivery.rs` 里基于 `nsh-package` 的验证和吊销列表，`catalog/roots.txt`，`toolup-core` 对 `nsh-package` 的依赖。两个锁文件里跟着去掉了它带来的签名库（`ed25519-dalek`、`curve25519-dalek` 等）。
- 保留：内置目录兜底、只收更高版本、读不懂的文件回退、`withdrawn`、启动时和每天一次的检查、设置里的开关和手动检查。
- 新增：sha512（`sha2` 已有）、解 tarball（`tar` 和 `flate2` 已有）、新文件 `stamp.rs` 做版本号和时间的换算。读 `latest` 和 `latest.rs` 的 `npm_latest` 是同一个请求。`integrity` 用的 base64 编码是 `delivery.rs` 里的十几行，没有新的依赖。
- `delivery.rs` 的 `pack` 和 `inspect` 留着，改成组装 npm 包和按应用的方式把它读回来，发布工具用。
- `build.rs` 读 `catalog.toml` 的 `package` 和 `published`，按“版本号”一节的规则算出内置目录的 N。
- 设置页显示目录的日期（由版本号换算）、源、上次检查和失败原因。“签名时间”一栏去掉。镜像开着时说明哪个源说了算。
- `tests/delivery.rs` 重写：官方源和镜像是内存里的两张表，覆盖两个源的回答不一致、镜像落后、镜像给的文件对不上、官方源不通这几种情况。

### 版本号

版本号不用人写。发布任务在发布的那一刻取 UTC 时间，写成 `年.月日.时分`。举例：

```text
发布时间  2026-12-11 09:30 UTC
npm 版本  2026.1211.930
N         202612110930
```

semver 不允许前导零，所以 1 月 5 日写成 `105`，09:30 写成 `930`，00:05 写成 `5`。应用把三段换算成 N（年×10^8 + 月日×10^4 + 时分）再比大小，设置页把 N 显示成日期和时间。

发布任务的规则：

| 情况 | 结果 |
|---|---|
| 工具文件和 npm 上 `latest` 的一致 | 不发布，运行成功 |
| 不一致 | 以当前时间为版本发布 |
| 当前时间算出的版本不比 `latest` 高 | 运行失败。一分钟里发了两次，或运行器的时钟有问题。再触发一次即可 |

发布任务总是检出 `main` 的最新提交。在 Actions 页上重跑一次旧的运行，发出去的也是最新的目录，旧内容不会顶着新的版本号出现。

应用内置的目录没有"发布的那一刻"可取，它的 N 在构建时从 git 得到：

| 情况 | 内置目录的 N |
|---|---|
| 正常构建 | 最后一次改动工具文件的提交时间：`git log -1 --format=%ct -- catalog/tools` |
| 工具文件有未提交的改动 | 构建时间 |
| 没有 git 的源码包 | 0：源上有什么就收什么 |

同一份目录，提交在前，发布在后，所以内置的 N 略小于这份目录发布时的版本。由此：

- 源上的目录比内置的新，或者一样，应用都会收。一样的时候多下载一次，几十 KB。
- 源或镜像停在比内置更旧的目录上，应用不收，不会退到出厂之前。
- 本地改了工具文件还没提交，构建出的应用认自己的目录最新，不会被源上的旧目录盖掉。

应用收下一个包之后，再比较的两边都是发布时间。

三点说明：

- 浅克隆里这条 git 命令返回 HEAD 的提交时间，比真实值晚。在主干上它仍然排在下一次目录改动之前，测试构建可以接受。发版构建要用完整历史。
- 人工触发后，`main` 上常有还没发布的目录改动。带着这些改动构建的应用，内置的 N 比已发布的版本大，用自己的目录。只有一种情况会反过来：某个目录改动的提交时间早于上一次发布，却在那之后才推到 `main`。这时应用先用源上的旧目录，直到下一次发布。发应用新版本前先触发一次发布，就避开了。
- 内置的 N 依赖提交者的时钟，时钟错了只影响这一个构建和源上目录的比较。发布出去的版本先后由运行器的时钟决定，不受它影响。

`catalog/catalog.toml` 的 `version` 字段和手写的 `catalog/CHANGELOG.md` 都去掉。包里的 `CHANGELOG.md` 由 `git log -- catalog/tools` 生成，一行一个提交：日期和提交的标题。包是公开的，这些标题跟着公开。

2026-12-11 的实测：npm 自带的 semver 7.8.6 接受这种版本号，拒绝带前导零的写法。从 2026-12-01 起连续 400 天的每一分钟按这个格式排，版本的先后和时间一致，跨年也一样。本仓库的内置目录现在算出 N 为 202612091705，深度为 1 的克隆算出 202612101617（HEAD 的时间）。

### 工作流

新文件 `.github/workflows/catalog-publish.yml`。它只有人工触发这一种启动方式：在仓库的 Actions 页上点 Run workflow，或运行 `gh workflow run catalog-publish.yml`。骨架如下：

```yaml
name: Publish catalog
on:
  workflow_dispatch:
    inputs:
      dry-run:
        description: Build the package and list what changed. Publish nothing.
        type: boolean
        default: false

permissions:
  contents: read

concurrency:
  group: catalog-publish
  cancel-in-progress: false

jobs:
  publish:
    if: github.ref == 'refs/heads/main'
    runs-on: ubuntu-latest
    environment: catalog
    permissions:
      contents: read
      id-token: write
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7
        with:
          ref: main
          fetch-depth: 0
          persist-credentials: false
      - uses: actions/setup-node@8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce # v7
        with:
          node-version: 24
          registry-url: https://registry.npmjs.org
          package-manager-cache: false
      # 取已发布的包，检查，组装，发布
```

`publish` 任务的步骤：

1. 用 `npm view` 问 npm 上有没有这个包。有就用 `npm pack` 取 `latest` 并解开，用来比内容。包还不存在时只有 `dry-run` 能往下走：第一个版本由人发布。
2. 运行 `publish_catalog`。它做目录校验，确认工具文件都已提交，按“版本号”里的表和已发布的内容比较，以当前时间为版本，生成 `CHANGELOG.md`，写出 npm 包目录，再用应用的代码把包读回来检查一遍。和已发布版本相比增、改、删了哪些工具文件，列在运行的摘要里。
3. 没有勾 `dry-run` 时运行 `npm publish`。npm CLI 用 GitHub 的 OIDC 令牌换一次性凭证。勾了 `dry-run` 时运行 `npm pack --dry-run`，列出包里的文件。
4. 等 npm 放出这个版本：每 20 秒问一次 `latest`，直到它是刚发布的版本，最多 30 分钟。
5. 请 npmmirror 同步这个包：`PUT https://registry-direct.npmmirror.com/-/package/toolup-catalog/syncs`，不带请求头和请求体。第 4 步等满 30 分钟还没放出时照样请求，并记一条警告。请求失败也只记警告，不算发布失败。

同步这一步的依据：2026-12-11 抽样，renovate 的最新版本发布 3 小时后 npmmirror 上还没有，`@types/node` 发布 6 小时的版本已经有。接口读自 npmmirror 网页上同步按钮的源码（cnpmweb）：它匿名发这个请求，成功时返回 201 和任务的 id。cnpmcore 用配置项 `syncMode` 决定收不收这种请求，npmmirror 线上的取值没有读到。

2026-12-11 第一次由工作流发布时，npmmirror 收下了请求（返回 `{"ok":true,...,"state":"waiting"}`），几秒后同步成功，但拷到的是前一个版本：npm 收下新版本后过了大约 2 分钟才放出来，这之前 `latest` 还是旧的。第 4 步就是为这个加的。

约束：

- 工作流里没有任何 secret。
- 合并到 `main` 不触发发布。`ci.yml` 照常在每次推送和 PR 上跑核心库的测试，其中一条检查内置目录没有问题。
- 触发需要仓库的写权限。触发时可以选分支，所以任务只在 `main` 上运行，选了别的分支就跳过。
- 检出 `main` 的最新提交，带完整历史（`fetch-depth: 0`），变更记录靠它生成。
- Trusted publishing 要求 npm 11.5.1 以上、Node 22.14.0 以上，只支持 GitHub 托管的运行器。
- 发布任务不用缓存（npm 文档的建议），用到的 action 按提交哈希固定，cargo 带 `--locked`。
- Trusted publisher 的配置项是仓库、工作流文件名和环境名，没有分支。按文档推断，不配环境时任何分支上同名的工作流都能发布。环境 `catalog` 限定 `main` 之后，发布才绑在 `main` 上。
- 同一时间只跑一个发布任务。
- 三个平台的配方实跑是设计文档要求的发布前检查。它是独立的工作，本 RFC 只留位置：做好后 `publish` 任务 `needs` 它。

### 身份和信任

| | 在哪 | 能做什么 | 出事后 |
|---|---|---|---|
| npm 上的包 | 你的 npm 账号，开 2FA | 发版本，改 trusted publisher | 找 npm 恢复账号。恢复不了就换包名，发新版应用 |
| Trusted publisher | npm 的包设置：仓库、工作流文件名、环境名 | 让那个工作流发布 | 在包设置里删掉 |
| 应用所问的源 | `registry.npmjs.org`，用户打开镜像开关时加上 npmmirror | 告诉应用最新的版本和 `integrity`，提供文件 | 镜像出事时，用户关掉镜像开关，应用就只问官方源。官方源连不上、镜像又被攻破的那段时间里，镜像用户会拿到伪造的目录 |

仓库现在是私有的，有两个后果：

- 环境 `catalog` 从一开始就配上，部署分支只允许 `main`。按 GitHub 文档，私有仓库用环境和分支限制需要 Pro 或 Team 套餐。
- 私有仓库发布时 npm 不生成 provenance。仓库公开后 trusted publishing 会自动带上它，任何人能在 npmjs.com 上看到每个版本来自哪个提交。

### 发布前的批准

定为：人工触发工作流后直接 `npm publish`，不用 npm 的分阶段发布（2026-12-11）。npm 对新建的 trusted publisher 默认只允许 `npm stage publish`，所以配置时要勾选允许 `npm publish`。

关口都在 GitHub 上：有仓库写权限的账号被盗，或工作流被攻破，就能把目录发给用户。守住它靠三样：GitHub 账号的 2FA，环境 `catalog` 对分支的限制，npm 账号的 2FA 加禁用 token。

以后想加一道不在 GitHub 上的关，改两处：工作流里的命令换成 `npm stage publish`，trusted publisher 去掉允许 `npm publish`。之后每次发布要在 npm 上用 2FA 批准。

应用这边有两条不变：安装、更新、卸载都由用户发起，确认框显示将要执行的完整命令。

### 第一次上线要做的事

这些步骤只做一次。2026-12-11 已做完第 1 到第 5 步，只剩第 6 步：

1. 在 GitHub 的仓库设置里建环境 `catalog`，部署分支只允许 `main`。
2. 手工发布一个占位版本：只有 `package.json`、`README.md` 和 `LICENSE`，没有工具文件。它只用来占住包名。
3. `main` 上有了工作流之后，添加 trusted publisher：`npm trust github toolup-catalog --file catalog-publish.yml --repo fengmk2/toolup --env catalog --allow-publish`。npm 保存时不校验这些值。
4. `npm access set mfa=publish toolup-catalog`，对应网页上的 "Require two-factor authentication and disallow tokens"。trusted publishing 不受影响。
5. 第 3 步之后 2 天之内触发一次工作流。它发布 `main` 上的目录，这一次也验证 npm 收工作流发的版本。
6. 把 `catalog/catalog.toml` 的 `published` 改成 `true`。之后构建的应用才会去取目录。

依据：npm 的 `npm trust` 说明写着包必须已经存在；npm 文档写着新配置要在 2 天内完成第一次成功发布，否则过期，不能再用也不能再改。

第 2 步发占位版本而不是当前目录：工作流在工具文件和 npm 上一致时不发布。第一版就是当前目录的话，工作流 2 天内没有东西可发，配置会过期。占位版本里没有工具文件，应用不会收它，工作流第一次运行就把 14 个工具文件全部发出去。

第 2 步和第 6 步的先后不能反：`published = true` 的应用会去问这个包名，名字要先在自己手里。

2026-12-11 实际发生的：

- 第 2 步的 `npm publish` 之后，npm 先把一个 `0.0.0-stage` 版本挂成 `latest`，说明是“分阶段发布的临时占位”。约 1 分半后放出占位版本 `2026.1211.209`，没有人批准什么。`0.0.0-stage` 留在版本列表里。
- 第 5 步的工作流发布了 `2026.1211.218`，14 个工具文件。npm 记下的发布者是 "GitHub Actions"，带着 trusted publisher 的配置 id，配置因此生效。

### 出错时

| 情况 | 处理 |
|---|---|
| 发布任务中途失败 | 再触发一次。npm 上已经有同样内容时不会再发一份 |
| 目录改了却没有触发发布 | 应用继续用旧目录。撤回一条有问题的配方时，合并之后要接着触发发布 |
| 发出去的目录有问题 | 发一个新版本修正，或把配方标为 `withdrawn`。npm 上的旧版本留着，应用只取更高的版本 |
| 镜像给的文件和 `integrity` 对不上 | 改从官方源下。官方源也不通就拒收，设置页显示原因，继续用手上的目录 |
| 官方源不通时收下了镜像给的目录 | 记为未确认。官方源恢复后对一次，不一致就丢掉，应用退回内置目录或换成官方的版本 |
| 包还不在 npm 上就触发了工作流 | 运行失败并说明原因。勾了 `dry-run` 时照常生成包、列出内容 |
| 镜像停在旧版本 | 镜像开关开着时官方源答了就以它为准，应用照样拿到新目录。官方源不通时发现不了 |
| npm 或镜像不可用 | 应用继续用手上的目录，没有就用内置的 |

## 接受后改了什么

2026-12-11 改完，都还没有提交：

- `product-design.md`：7.5 节按本 RFC 重写，D13 更新，第 11 节去掉“下发地址”“根密钥”“目录包标识”三个待定项，换成“目录的第一次发布”，风险表里两行改成 npm 账号的 2FA、trusted publishing 和镜像。
- `catalog/README.md` 的版本和发布一节，`README.md` 里讲目录下发的几段。
- 代码：见“应用端代码改动”。
- 工作流：`.github/workflows/catalog-publish.yml`。
- 仓库根目录的 `LICENSE`。

验证过的和没验证的，见 `product-design.md` 7.5 节末尾。

## 不在范围

- 三个平台的配方实跑。
- 图标随目录下发。
- 定时重发，用来证明目录仍是最新的。
- 应用验证 npm provenance。

## 考虑过的其他做法

| 做法 | 没选的原因 |
|---|---|
| 自己签名（第 1 稿） | 见"为什么不签名，也不验签" |
| 验 npm 的 registry 签名（第 2、3 稿） | 见"为什么不签名，也不验签" |
| 应用验 npm provenance | 私有仓库不生成 provenance，应用要带 Sigstore 验证。仓库公开后可以再评估：它能把"出自哪个仓库的哪个工作流"也绑进验证，补上 npm 账号被盗这一行 |
| GitHub Release 的附件 | 国内访问不稳，工作流还需要 `contents: write` |
| 合并到 `main` 后自动发布（第 2 稿） | 每次合并都发一版，半成品也会发出去，发布的时机不由人定 |
| npm 分阶段发布：每次发布在 npm 上用 2FA 批准 | 能防 GitHub 账号被盗。决定不用，发布保持一步 |
| GitHub 环境的审批人 | Free、Pro、Team 套餐下只对公开仓库开放，关口仍在 GitHub |
| 版本号手写（第 2 稿） | 多一步人工，漏了要补提交 |
| 版本号取提交时间 | 同一份目录在应用里和 npm 上数字相等，重跑天然不重复。但版本读出来是提交的日期，PR 用合并提交时可能比发布早很多天，发布的先后还依赖提交者的时钟 |
| CI 算出版本号后提交回 `main` | 工作流要有仓库的写权限，本地每次推送前都要先拉 |

## 已定

2026-12-11 确认：

- 不自己签名，也不验 npm 的 registry 签名。应用信任所问的 npm 源，核对 `integrity`，官方源答了就以它的为准。
- 包名 `toolup-catalog`。
- 版本号自动生成：取发布那一刻的 UTC 时间，格式 `年.月日.时分`。
- 发布由人手动触发工作流，合并到 `main` 不自动发布。
- 触发后直接 `npm publish`，不用 npm 的分阶段发布。
- 环境 `catalog` 从一开始就配上，只允许 `main`。
- 发布后通知 npmmirror 同步，失败不算发布失败。
- 镜像开关关着、官方源连不上时，应用不改问 npmmirror。
- 许可证 MIT。

实现时定下的（2026-12-11），第 4 稿里没有或写法不同：

- `catalog/catalog.toml` 用 `published` 这个开关决定应用问不问源。第 4 稿写的是第一次发布后再把包名写进去。包名现在一直在文件里，发布工具要用它。
- 镜像开着时先问官方源，官方源没有回答才问镜像。第 4 稿写的是两个源都问。少一个请求，结果相同。
- 靠镜像的回答收下的目录记为未确认，官方源恢复后对一次。
- 日期晚于当前时间一天以上的版本拒收。
- 解包上限 32 MiB。
- 包里带 `LICENSE`。
- 包还不在 npm 上时，工作流只允许 `dry-run`。
- npm 上的第一版是不含工具文件的占位版本，真正的目录由工作流第一次发布。发布工具把没有 `tools/` 的已发布包当作没有工具文件。

## 留给你的事

- “第一次上线要做的事”里的第 6 步：把 `published` 改成 `true`。
- `LICENSE` 里版权人一行写的是 "Toolup contributors"，是实现时填的，要你确认。
- 包里的 `CHANGELOG.md` 公开改动过工具文件的提交标题。`2026.1211.218` 里已经有两条。

## 参考

以下页面读于 2026-12-11，本文关于 npm 和 GitHub 的说法以它们为准：

- npm trusted publishing：https://docs.npmjs.com/trusted-publishers
- npm 分阶段发布：https://docs.npmjs.com/staged-publishing
- npm registry 签名：https://docs.npmjs.com/about-registry-signatures
- npm 验证 registry 签名：https://docs.npmjs.com/verifying-registry-signatures
- npm provenance：https://docs.npmjs.com/generating-provenance-statements
- GitHub 环境：https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments
- GitHub 工作流语法（`permissions`）：https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax
- GitHub 手动运行工作流：https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow
- cnpmcore 的同步接口：https://github.com/cnpm/cnpmcore/blob/master/docs/internal-api.md
- npmmirror 网页的源码（同步按钮）：https://github.com/cnpm/cnpmweb
- GitHub 并发控制：https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency
