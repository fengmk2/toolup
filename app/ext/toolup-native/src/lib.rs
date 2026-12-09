//! The interface's way into the core: `App.tsx` imports `Toolup` from `toolup-native`. NSH
//! generates the TypeScript declarations from this file into `.nsh/types/toolup-native.d.ts`.

use nsh_core::prelude::*;
use toolup_core::{Catalog, Machine};

#[native_module("toolup-native")]
fn native(registry: &mut Registry) {
    registry.module::<Toolup>();
}

/// The Toolup core.
#[module]
pub struct Toolup;

#[module]
impl Toolup {
    /// The tools of the built-in catalog with their recipes, as JSON: `Tool[]`.
    pub fn catalog() -> String {
        serde_json::to_string(Catalog::builtin().tools()).unwrap_or_default()
    }

    /// Scans this machine for installed tools, off the interface's thread. Resolves to the
    /// report as JSON: `Report`.
    pub async fn scan() -> Result<String, String> {
        let report = blocking(|| toolup_core::scan(Catalog::builtin(), &Machine::current()));
        let report = report
            .await
            .map_err(|error| format!("the scan stopped: {error}"))?;
        serde_json::to_string(&report).map_err(|error| error.to_string())
    }
}
