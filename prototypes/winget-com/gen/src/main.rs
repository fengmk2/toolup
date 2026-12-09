//! Writes Rust bindings for WinGet's COM interface from its metadata file.
//!
//!   gen <Microsoft.Management.Deployment.winmd> <bindings.rs> [--full]
//!
//! `gen.sh` fetches the metadata file and calls this.

/// The COM functions the prototype calls to start COM and create WinGet's objects.
const WIN32: [&str; 5] = [
    "CoInitializeEx",
    "CoUninitialize",
    "CoCreateInstance",
    "COINIT_MULTITHREADED",
    "CLSCTX_ALL",
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let full = args.iter().any(|arg| arg == "--full");
    let paths: Vec<&String> = args.iter().filter(|arg| !arg.starts_with("--")).collect();
    let [winmd, out] = paths[..] else {
        eprintln!("usage: gen <Microsoft.Management.Deployment.winmd> <bindings.rs> [--full]");
        std::process::exit(2);
    };

    let mut bindgen = windows_bindgen::builder();
    bindgen
        // WinGet's own types, and the Windows metadata they refer to (collections, async).
        .input(winmd)
        .input_default()
        .filter("Microsoft.Management.Deployment")
        .filters(WIN32)
        .output(out);
    if full {
        bindgen.full();
    }
    let changed = bindgen.write();
    println!("{out}: {}", if changed { "written" } else { "unchanged" });
}
