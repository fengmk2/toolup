//! Lists the installed packages through WinGet's COM interface and prints a JSON report.
//!
//! WinGet runs a COM server of its own. This program asks COM for the server's `PackageManager`
//! by class id and calls it through `bindings.rs`, which `gen.sh` writes from WinGet's metadata.
//! It only reads: it installs nothing, changes no source and accepts no source agreement.
//!
//!   toolup-proto-winget-com [--limited] [--out <report.json>]
//!
//! `--limited` runs the same thing in a child process with the rights of a program that was not
//! started as administrator.

#[cfg(windows)]
#[allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    dead_code,
    clippy::all
)]
#[path = "../../../crates/toolup-core/src/winget/bindings.rs"]
mod bindings;

#[cfg(windows)]
mod process;

#[cfg(windows)]
mod winget;

#[cfg(windows)]
fn main() {
    let mut limited = false;
    let mut out = format!("winget-com-{}.json", std::env::consts::ARCH);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--limited" => limited = true,
            "--out" => out = args.next().unwrap_or_else(|| usage()),
            _ => usage(),
        }
    }

    if limited {
        match process::run_limited(&["--out".to_string(), out]) {
            Ok(code) => std::process::exit(code as i32),
            Err(error) => {
                eprintln!("could not start with limited rights: {error}");
                std::process::exit(3);
            }
        }
    }

    let report = winget::report();
    let text = serde_json::to_string_pretty(&report).expect("a JSON report");
    println!("{text}");
    if let Err(error) = std::fs::write(&out, &text) {
        eprintln!("could not write {out}: {error}");
    }
    // The run counts as passed when the plain list of installed packages came back.
    let listed = report["installed"]["ok"].as_bool().unwrap_or(false);
    std::process::exit(if listed { 0 } else { 1 });
}

#[cfg(windows)]
fn usage() -> ! {
    eprintln!("usage: toolup-proto-winget-com [--limited] [--out <report.json>]");
    std::process::exit(2);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("this prototype runs on Windows only");
    std::process::exit(2);
}
