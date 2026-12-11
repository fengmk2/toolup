//! WinGet's COM interface, `Microsoft.Management.Deployment`: the installed packages, matched
//! against the `winget` source. WinGet runs the COM server in a process of its own, and the
//! bindings come from its metadata file (`prototypes/winget-com/gen.sh`).

use std::path::PathBuf;

use windows_collections::IVectorView;
use windows_core::{Error, GUID, HSTRING, Interface, RuntimeType};

use super::bindings::*;
use super::{Installed, REGISTER};
use crate::store;

// Class ids of WinGet's out-of-process COM server, from winget-cli
// `src/Microsoft.Management.Deployment/Public/ComClsids.h`. The constructors in the bindings
// (`PackageManager::new()`) work only inside a packaged app.
const PACKAGE_MANAGER: GUID = GUID::from_u128(0xC53A4F16_787E_42A4_B304_29EFFB4BF597);
const FIND_PACKAGES_OPTIONS: GUID = GUID::from_u128(0x572DED96_9C60_4526_8F92_EE7D91D38C1A);
const CREATE_COMPOSITE_PACKAGE_CATALOG_OPTIONS: GUID =
    GUID::from_u128(0x526534B8_7E46_47C8_8416_B1685C327D37);

/// From the Windows SDK: a COM server that runs in a process of its own.
const CLSCTX_LOCAL_SERVER: u32 = 0x4;

/// WinGet's metadata file, from Microsoft's NuGet package `Microsoft.WindowsPackageManager.ComInterop`
/// 1.29.380 (MIT license). COM builds the proxies for WinGet's interfaces from it, and Windows
/// looks for it in the directory of the program.
const METADATA: &[u8] = include_bytes!("Microsoft.Management.Deployment.winmd");
const METADATA_NAME: &str = "Microsoft.Management.Deployment.winmd";

/// What WinGet reports as installed. Call it on a thread that has not started COM.
pub fn installed() -> Result<Vec<Installed>, String> {
    let placed = place_metadata();
    // SAFETY: the thread is Toolup's own and calls nothing else of COM.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED as u32) }
        .ok()
        .map_err(|error| explain(&error, &placed))?;
    let found = read().map_err(|failure| match failure {
        Failure::Com(error) => explain(&error, &placed),
        Failure::Said(text) => text,
    });
    // SAFETY: `read` dropped every object it made.
    unsafe { CoUninitialize() };
    found
}

/// Puts WinGet's metadata file beside this program, unless it is there. The Windows packages carry
/// it; a program built another way (a test, `nsh run`) gets it here.
fn place_metadata() -> Result<(), String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let dir = program
        .parent()
        .ok_or_else(|| format!("{} has no directory", program.display()))?;
    let path = dir.join(METADATA_NAME);
    if std::fs::read(&path).is_ok_and(|bytes| bytes == METADATA) {
        return Ok(());
    }
    store::save_bytes(&path, METADATA)
        .map_err(|error| format!("{} could not be written: {error}", path.display()))
}

enum Failure {
    Com(Error),
    /// WinGet answered, and the answer was not a list of packages.
    Said(String),
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Failure::Com(error)
    }
}

fn read() -> Result<Vec<Installed>, Failure> {
    let manager: PackageManager = create(&PACKAGE_MANAGER)?;
    let winget =
        manager.GetPredefinedPackageCatalog(PredefinedPackageCatalog::OpenWindowsCatalog)?;
    // Accepting a source's agreements is the user's call. The `winget` source asks for none.
    winget.SetAcceptSourceAgreements(false)?;
    let options: CreateCompositePackageCatalogOptions =
        create(&CREATE_COMPOSITE_PACKAGE_CATALOG_OPTIONS)?;
    options.Catalogs()?.Append(&winget)?;
    // The installed packages, each with what the source knows of it: not all the source offers.
    options.SetCompositeSearchBehavior(CompositeSearchBehavior::LocalCatalogs)?;
    let connection = manager.CreateCompositePackageCatalog(&options)?.Connect()?;
    let catalog = match connection.Status()? {
        ConnectResultStatus::Ok => connection.PackageCatalog()?,
        // The source is out of reach (no network, say): the installed packages still have their
        // versions and locations, without the source's ids and updates.
        _ => {
            let local = manager.GetLocalPackageCatalog(LocalPackageCatalog::InstalledPackages)?;
            let connection = local.Connect()?;
            if connection.Status()? != ConnectResultStatus::Ok {
                return Err(Failure::Said(
                    "WinGet could not open its list of installed packages".to_string(),
                ));
            }
            connection.PackageCatalog()?
        }
    };
    // No selector and no filter: every installed package.
    let found = catalog.FindPackages(&create::<FindPackagesOptions>(&FIND_PACKAGES_OPTIONS)?)?;
    if found.Status()? != FindPackagesResultStatus::Ok {
        return Err(Failure::Said(format!(
            "WinGet could not list the installed packages (status {})",
            found.Status()?.0
        )));
    }
    let mut packages = Vec::new();
    for found in items(&found.Matches()?)? {
        packages.push(package(&found.CatalogPackage()?)?);
    }
    Ok(packages)
}

fn package(package: &CatalogPackage) -> Result<Installed, Error> {
    // WinGet gives no object where a package has no such version, which the bindings turn into
    // an error.
    let installed = package.InstalledVersion().ok();
    let newer = match package.IsUpdateAvailable()? {
        true => package.DefaultInstallVersion().ok(),
        false => None,
    };
    let location = installed.as_ref().and_then(|version| {
        let location = version
            .GetMetadata(PackageVersionMetadataField::InstalledLocation)
            .ok()?;
        Some(PathBuf::from(text(&location))).filter(|path| !path.as_os_str().is_empty())
    });
    Ok(Installed {
        id: text(&package.Id()?),
        version: installed.and_then(|version| Some(text(&version.Version().ok()?))),
        newer: newer.and_then(|version| Some(text(&version.Version().ok()?))),
        location,
    })
}

/// What a COM error means here, in words for the user.
fn explain(error: &Error, placed: &Result<(), String>) -> String {
    match error.code().0 as u32 {
        // "Class not registered": creating WinGet's object failed.
        0x8004_0154 => format!(
            "WinGet is not available for this user: App Installer, which brings it, is not \
             installed or not registered. To register it, run in PowerShell: {REGISTER}"
        ),
        // "The process has no package identity": Windows found no proxy for WinGet's interface.
        0x8007_3D54 => match placed {
            Err(why) => format!("Windows could not use WinGet's interface: {why}"),
            Ok(()) => format!(
                "Windows could not use WinGet's interface, though {METADATA_NAME} is beside \
                 Toolup"
            ),
        },
        code => format!(
            "WinGet's interface answered 0x{code:08X}: {}",
            error.message()
        ),
    }
}

/// Creates one of the COM server's objects.
fn create<T: Interface>(class: &GUID) -> Result<T, Error> {
    // SAFETY: `class` points at a GUID for the length of the call; no outer object is passed.
    unsafe { CoCreateInstance(class, None, CLSCTX_LOCAL_SERVER) }
}

fn text(value: &HSTRING) -> String {
    value.to_string_lossy()
}

/// The elements of a WinRT list.
fn items<T: RuntimeType + 'static>(list: &IVectorView<T>) -> Result<Vec<T>, Error> {
    (0..list.Size()?).map(|index| list.GetAt(index)).collect()
}
