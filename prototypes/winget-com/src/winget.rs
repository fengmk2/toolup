//! The calls to WinGet's COM server, and the report built from them.

use std::time::Instant;

use serde_json::{json, Value};
use windows_collections::IVectorView;
use windows_core::{Error, IInspectable, IUnknown, Interface, Result, RuntimeType, GUID, HSTRING};

use crate::bindings::*;

// Class ids of WinGet's out-of-process COM server, from winget-cli
// `src/Microsoft.Management.Deployment/Public/ComClsids.h`. The types have constructors in the
// bindings too (`PackageManager::new()`), but those only work inside a packaged app.
const PACKAGE_MANAGER: GUID = GUID::from_u128(0xC53A4F16_787E_42A4_B304_29EFFB4BF597);
const FIND_PACKAGES_OPTIONS: GUID = GUID::from_u128(0x572DED96_9C60_4526_8F92_EE7D91D38C1A);
const CREATE_COMPOSITE_PACKAGE_CATALOG_OPTIONS: GUID =
    GUID::from_u128(0x526534B8_7E46_47C8_8416_B1685C327D37);

/// From the Windows SDK: a COM server that runs in a process of its own.
const CLSCTX_LOCAL_SERVER: u32 = 0x4;

/// How many packages a step shows in full.
const SAMPLE: usize = 8;

/// Everything this prototype finds out, as JSON.
pub fn report() -> Value {
    let mut report = json!({
        "arch": std::env::consts::ARCH,
        "process": crate::process::describe(),
        "metadataNextToProgram": metadata_next_to_program(),
    });

    // SAFETY: called once, before any other COM call on this thread.
    let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED as u32) };
    if let Err(error) = started.ok() {
        report["activate"] = failure(&error);
        return report;
    }

    let (activation, manager) = activate();
    report["activate"] = activation;
    let Some(manager) = manager else {
        return report;
    };

    // Added to the interface after its first version: WinGet 1.11 answers "no such interface"
    // (0x80004002). The message COM attaches to that error can be a stale one.
    report["version"] = match manager.Version() {
        Ok(version) => json!({ "ok": true, "value": text(&version) }),
        Err(error) => failure(&error),
    };
    report["sources"] = step(|| sources(&manager));
    report["installed"] = step(|| installed(&manager));
    // Twice: the first connection may update the source's index over the network.
    report["withSource"] = step(|| with_source(&manager, false));
    report["withSourceAgain"] = step(|| with_source(&manager, false));
    report["withSourceOffline"] = step(|| with_source(&manager, true));
    report["withAllSources"] = step(|| with_all_sources(&manager));
    report
}

/// Whether WinGet's metadata file lies in this program's directory, where Windows looks for it
/// when it builds the proxies for WinGet's interfaces.
fn metadata_next_to_program() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("Microsoft.Management.Deployment.winmd")))
        .is_some_and(|winmd| winmd.is_file())
}

/// Creates WinGet's package manager in three steps, so the report shows which one fails: the
/// object, its class name, and the interface this program calls.
///
/// Each of the first and the last step failed on a test machine, for the reason `hint` gives.
fn activate() -> (Value, Option<PackageManager>) {
    let (object, ms) = timed(|| create::<IUnknown>(&PACKAGE_MANAGER));
    let object = match object {
        Ok(object) => object,
        Err(error) => {
            let activation = json!({ "ok": false, "object": failure(&error), "hint": hint(&error) });
            return (activation, None);
        }
    };
    let mut activation = json!({ "object": { "ok": true, "ms": ms } });

    let name = object.cast::<IInspectable>().and_then(|object| object.GetRuntimeClassName());
    activation["className"] = match name {
        Ok(name) => json!(text(&name)),
        Err(error) => failure(&error),
    };

    // The object lives in another process, so COM needs a proxy for WinGet's interface in this
    // one. Windows builds it from WinGet's metadata file.
    let (manager, ms) = timed(|| object.cast::<PackageManager>());
    match manager {
        Ok(manager) => {
            activation["interface"] = json!({ "ok": true, "ms": ms });
            activation["ok"] = json!(true);
            (activation, Some(manager))
        }
        Err(error) => {
            activation["interface"] = failure(&error);
            activation["hint"] = json!(hint(&error));
            activation["ok"] = json!(false);
            (activation, None)
        }
    }
}

/// What an activation error meant on the test machines.
fn hint(error: &Error) -> Option<&'static str> {
    match error.code().0 as u32 {
        // "Class not registered": creating the object failed. Microsoft's fix is
        // `Add-AppxPackage -RegisterByFamilyName -MainPackage Microsoft.DesktopAppInstaller_8wekyb3d8bbwe`.
        0x8004_0154 => Some("App Installer, WinGet's package, is not registered for this user"),
        // "The process has no package identity": asking for the interface failed.
        0x8007_3D54 => Some("Microsoft.Management.Deployment.winmd is not next to this program"),
        _ => None,
    }
}

/// Creates one of the COM server's objects.
fn create<T: Interface>(class: &GUID) -> Result<T> {
    // SAFETY: `class` points at a GUID for the length of the call; no outer object is passed.
    unsafe { CoCreateInstance(class, None, CLSCTX_LOCAL_SERVER) }
}

/// The sources WinGet knows (`winget source list`), and how many agreements each asks for.
fn sources(manager: &PackageManager) -> Result<Value> {
    let mut list = Vec::new();
    for reference in items(&manager.GetPackageCatalogs()?)? {
        let info = reference.Info()?;
        // Reading the agreements may ask the source's server for them.
        let (agreements, ms) = timed(|| {
            let mut labels = Vec::new();
            for agreement in items(&reference.SourceAgreements()?)? {
                labels.push(text(&agreement.Label()?));
            }
            Ok(labels)
        });
        list.push(json!({
            "name": text(&info.Name()?),
            "id": text(&info.Id()?),
            "type": text(&info.Type()?),
            "origin": match info.Origin()? {
                PackageCatalogOrigin::Predefined => "predefined",
                PackageCatalogOrigin::User => "user",
                _ => "unknown",
            },
            "agreements": match agreements {
                Ok(labels) => json!({ "ok": true, "count": labels.len(), "labels": labels, "ms": ms }),
                Err(error) => failure(&error),
            },
            // What WinGet does about the agreements when the caller says nothing.
            "acceptsAgreementsByDefault": match reference.AcceptSourceAgreements() {
                Ok(accepts) => json!(accepts),
                Err(error) => failure(&error),
            },
        }));
    }
    Ok(json!({ "count": list.len(), "list": list }))
}

/// What is installed, from WinGet's local catalog alone: no source is asked.
fn installed(manager: &PackageManager) -> Result<Value> {
    let reference = manager.GetLocalPackageCatalog(LocalPackageCatalog::InstalledPackages)?;
    find(&reference)
}

/// What is installed, matched against the `winget` source: each package gets the id it has in
/// that source and whether the source has a newer version.
///
/// `offline` asks the source only for what it recorded about packages installed from it, which
/// WinGet's interface says needs no network.
fn with_source(manager: &PackageManager, offline: bool) -> Result<Value> {
    let winget = manager.GetPredefinedPackageCatalog(PredefinedPackageCatalog::OpenWindowsCatalog)?;
    // Accepting a source's agreements is the user's call, so this program accepts none.
    winget.SetAcceptSourceAgreements(false)?;
    if offline {
        winget.SetInstalledPackageInformationOnly(true)?;
    }
    composite(manager, &[winget])
}

/// The same against every source WinGet knows, the Microsoft Store source included, still
/// without accepting an agreement. Where the user has not accepted them, the connection reports
/// so instead of listing packages.
fn with_all_sources(manager: &PackageManager) -> Result<Value> {
    let references = items(&manager.GetPackageCatalogs()?)?;
    for reference in &references {
        reference.SetAcceptSourceAgreements(false)?;
    }
    composite(manager, &references)
}

/// Lists the installed packages matched against `sources`.
fn composite(manager: &PackageManager, sources: &[PackageCatalogReference]) -> Result<Value> {
    let options =
        create::<CreateCompositePackageCatalogOptions>(&CREATE_COMPOSITE_PACKAGE_CATALOG_OPTIONS)?;
    let catalogs = options.Catalogs()?;
    for source in sources {
        catalogs.Append(source)?;
    }
    // Installed packages only, not everything the sources offer.
    options.SetCompositeSearchBehavior(CompositeSearchBehavior::LocalCatalogs)?;
    find(&manager.CreateCompositePackageCatalog(&options)?)
}

/// Connects to a catalog, lists every package in it and reads each package's fields.
fn find(reference: &PackageCatalogReference) -> Result<Value> {
    let (connection, connect_ms) = timed(|| reference.Connect());
    let connection = connection?;
    let status = connection.Status()?;
    if status != ConnectResultStatus::Ok {
        return Ok(json!({
            "ok": false,
            "connect": match status {
                ConnectResultStatus::CatalogError => "catalog error",
                ConnectResultStatus::SourceAgreementsNotAccepted => "source agreements not accepted",
                _ => "unknown",
            },
            "connectMs": connect_ms,
        }));
    }
    let catalog = connection.PackageCatalog()?;

    // No selector and no filter: every package.
    let options = create::<FindPackagesOptions>(&FIND_PACKAGES_OPTIONS)?;
    let (found, find_ms) = timed(|| catalog.FindPackages(&options));
    let found = found?;
    let status = found.Status()?;
    if status != FindPackagesResultStatus::Ok {
        return Ok(json!({ "ok": false, "find": status.0, "connectMs": connect_ms, "findMs": find_ms }));
    }

    let (packages, read_ms) = timed(|| {
        let mut packages = Vec::new();
        for found in items(&found.Matches()?)? {
            packages.push(Package::read(&found.CatalogPackage()?)?);
        }
        Ok(packages)
    });
    let packages = packages?;

    // Packages a source knows first: they are the ones Toolup can match to its catalog.
    let known = packages.iter().filter(|package| package.source.is_some());
    let unknown = packages.iter().filter(|package| package.source.is_none());
    let sample: Vec<Value> = known.chain(unknown).take(SAMPLE).map(Package::json).collect();
    Ok(json!({
        "connectMs": connect_ms,
        "findMs": find_ms,
        "readMs": read_ms,
        "count": packages.len(),
        "withSource": packages.iter().filter(|package| package.source.is_some()).count(),
        "updateAvailable": packages.iter().filter(|package| package.update).count(),
        "sample": sample,
    }))
}

/// One installed package, as Toolup would keep it.
struct Package {
    id: String,
    name: String,
    installed: Option<String>,
    /// The version the source would install now.
    available: Option<String>,
    /// The source that knows this package.
    source: Option<String>,
    update: bool,
}

impl Package {
    fn read(package: &CatalogPackage) -> Result<Self> {
        // WinGet returns no object where a package has no such version. The bindings turn that
        // into an error, which `.ok()` turns into `None`.
        let installed = package.InstalledVersion().ok();
        let available = package.DefaultInstallVersion().ok();
        let source = available
            .as_ref()
            .and_then(|version| version.PackageCatalog().ok())
            .and_then(|catalog| catalog.Info().ok())
            .and_then(|info| info.Name().ok());
        Ok(Self {
            id: text(&package.Id()?),
            name: text(&package.Name()?),
            installed: installed.and_then(|version| version.Version().ok()).map(|v| text(&v)),
            available: available.and_then(|version| version.Version().ok()).map(|v| text(&v)),
            source: source.map(|name| text(&name)),
            update: package.IsUpdateAvailable()?,
        })
    }

    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "installed": self.installed,
            "available": self.available,
            "source": self.source,
            "update": self.update,
        })
    }
}

/// Runs one part of the report. A failure becomes part of the report, and the next part still runs.
fn step(run: impl FnOnce() -> Result<Value>) -> Value {
    let (result, ms) = timed(run);
    match result {
        Ok(mut value) => {
            if value.get("ok").is_none() {
                value["ok"] = json!(true);
            }
            value["ms"] = json!(ms);
            value
        }
        Err(error) => failure(&error),
    }
}

fn timed<T>(run: impl FnOnce() -> Result<T>) -> (Result<T>, u64) {
    let started = Instant::now();
    let result = run();
    (result, started.elapsed().as_millis() as u64)
}

fn failure(error: &Error) -> Value {
    json!({
        "ok": false,
        "hresult": format!("0x{:08X}", error.code().0 as u32),
        "message": error.message(),
    })
}

fn text(value: &HSTRING) -> String {
    value.to_string_lossy()
}

/// The elements of a WinRT list.
fn items<T: RuntimeType + 'static>(list: &IVectorView<T>) -> Result<Vec<T>> {
    (0..list.Size()?).map(|index| list.GetAt(index)).collect()
}
