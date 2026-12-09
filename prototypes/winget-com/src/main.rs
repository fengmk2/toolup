//! Lists the installed packages through WinGet's COM interface and prints a JSON report.
//!
//! WinGet runs a COM server of its own. This program asks COM for the server's `PackageManager`
//! by class id and calls it through `bindings.rs`, which `gen.sh` writes from WinGet's metadata.
//! It only reads: it installs nothing, changes no source and accepts no source agreement.
//!
//!   toolup-proto-winget-com            # prints the report, writes winget-com-<arch>.json

#[cfg(windows)]
#[allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    dead_code,
    clippy::all
)]
mod bindings;

#[cfg(windows)]
mod winget;

#[cfg(windows)]
fn main() {
    let report = winget::report();
    let text = serde_json::to_string_pretty(&report).expect("a JSON report");
    println!("{text}");
    let file = format!("winget-com-{}.json", std::env::consts::ARCH);
    if let Err(error) = std::fs::write(&file, &text) {
        eprintln!("could not write {file}: {error}");
    }
    // The run counts as passed when the plain list of installed packages came back.
    let listed = report["installed"]["ok"].as_bool().unwrap_or(false);
    std::process::exit(if listed { 0 } else { 1 });
}

#[cfg(not(windows))]
fn main() {
    eprintln!("this prototype runs on Windows only");
    std::process::exit(2);
}
