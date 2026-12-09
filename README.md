# Toolup

One place to install, update and remove developer command-line tools, as a desktop app and a terminal app built
with [NSH](https://github.com/longbridge/nsh). For each tool and platform, Toolup maintains one official install
method, so users do not choose between package managers.

Work in progress. The v1 scope is fixed and the prototypes have answered their questions. The first page runs on
macOS as a window and in a terminal: Installed, read-only. It scans the machine, lists every installation of each
catalog tool with its source and path, and marks the ones that came from another source than the catalog's recipe.
Installing, updating and uninstalling are not built yet.

- [product-design.md](product-design.md): user needs, product design and the v1 scope (in Chinese)
- [catalog](catalog): the tools and their install methods, one TOML file per tool
- [crates/toolup-core](crates/toolup-core): the core library, which reads the catalog and scans the machine
- [app](app): the NSH app (TSX), and `ext/toolup-native`, the Rust module that hands the core to it
- [prototypes](prototypes): direct install of official binaries, terminal app packaging, reading WinGet
- [placeholder/crate](placeholder/crate): the `toolup` 0.0.1 crate that holds the name on crates.io

## Develop

You need Rust and NSH 0.9.0.

```sh
cargo test -p toolup-core                  # the catalog's checks, and the scan on a machine built in a temp dir
cargo run -p toolup-core --example scan    # scan this machine and print the table (--json prints the report)
```

The app's commands run in `app/`:

```sh
nsh run                                    # the desktop app
nsh run --target tui                       # the terminal app
nsh check                                  # type check
nsh test                                   # the interface tests, headless
nsh test machine.test.tsx --target tui     # the real scan on the terminal host (--target macos for a window)
```

`App.test.tsx` replaces the scan with a fixed report, which NSH supports in headless runs only. `machine.test.tsx`
uses the real core, so it is the file to run with `--target`.
