//! Signs the catalog of this source tree as the package the apps fetch.
//!
//! ```text
//! cargo run -p toolup-core --example publish_catalog -- <release.secret> <release.cert> <out dir>
//! ```
//!
//! `nsh keygen` makes the release key, and `nsh certify --apps com.example.toolup.catalog`
//! makes its certificate with the root key. The package goes to `<out dir>/catalog.nshpkg`.
//! Nothing is written unless all of this holds:
//!
//! - every tool file passes the catalog's checks,
//! - `catalog/CHANGELOG.md` has an entry for the version of `catalog/catalog.toml`,
//! - the version is higher than that of the package already in `<out dir>`,
//! - an app that trusts the keys of `catalog/roots.txt` takes the package.
//!
//! A fourth argument names the public key of a root to check against in place of
//! `catalog/roots.txt`: a rehearsal with test keys.

use std::path::Path;
use std::process::ExitCode;

use nsh_package::{Certificate, SecretKey};
use toolup_core::Catalog;
use toolup_core::catalog::{FILES, VERSION};
use toolup_core::delivery::{self, PACKAGE, Shipped};

const USAGE: &str = "usage: publish_catalog <release.secret> <release.cert> <out dir> [<root.pub>]";

fn main() -> ExitCode {
    match publish() {
        Ok(done) => {
            println!("{done}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("not published: {why}");
            ExitCode::FAILURE
        }
    }
}

fn publish() -> Result<String, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [key, certificate, out, rehearsal @ ..] = args.as_slice() else {
        return Err(USAGE.to_string());
    };
    let read =
        |path: &str| std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"));

    let (_, problems) = Catalog::parse(FILES.iter().copied());
    if !problems.is_empty() {
        let list: Vec<String> = problems.iter().map(|problem| problem.to_string()).collect();
        return Err(format!("the catalog has problems:\n{}", list.join("\n")));
    }
    let changes = include_str!("../../../catalog/CHANGELOG.md");
    let heading = format!("## {VERSION} ");
    if !changes.lines().any(|line| line.starts_with(&heading)) {
        return Err(format!(
            "catalog/CHANGELOG.md has no entry `{heading}(date)` for this version"
        ));
    }
    let target = Path::new(out).join(PACKAGE);
    if let Ok(published) = std::fs::read(&target) {
        let header = nsh_package::verify_signature(&published);
        let header = header.map_err(|error| format!("{}: {error}", target.display()))?;
        let published = header.app().build;
        if VERSION <= published {
            return Err(format!(
                "version {VERSION} is not higher than {published}, the version of {}: raise \
                 `version` in catalog/catalog.toml",
                target.display()
            ));
        }
    }

    let key = SecretKey::from_base64(read(key)?.trim()).map_err(|error| error.to_string())?;
    let certificate: Certificate = serde_json::from_str(&read(certificate)?)
        .map_err(|error| format!("{certificate}: {error}"))?;
    let package = delivery::pack(VERSION, FILES, &key, &certificate)?;

    let roots = match rehearsal {
        [root] => vec![read(root)?.trim().to_string()],
        _ => Shipped::builtin().roots,
    };
    if roots.is_empty() {
        return Err("catalog/roots.txt has no root key: no app takes a package".to_string());
    }
    let read_back = delivery::inspect(&package, &roots);
    let info = read_back.map_err(|error| format!("an app refuses the package: {error}"))?;
    if !info.unread.is_empty() {
        return Err(format!("an app cannot read {}", info.unread.join(", ")));
    }

    std::fs::create_dir_all(out).map_err(|error| format!("{out}: {error}"))?;
    std::fs::write(&target, &package).map_err(|error| format!("{}: {error}", target.display()))?;
    Ok(format!(
        "catalog {VERSION}: {} tool files, {} bytes, signed by key {}: {}",
        FILES.len(),
        package.len(),
        key.public().id(),
        target.display()
    ))
}
