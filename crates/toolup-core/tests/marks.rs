//! The app shows each tool of the catalog with its mark. A tool added to the catalog comes with its
//! mark in `app/src/icons/tools`, or that folder's README says why it has none.

use std::fs;
use std::path::Path;

use toolup_core::Catalog;

#[test]
fn every_tool_of_the_catalog_has_its_mark_or_a_reason() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/src");
    let icons = app.join("icons/tools");
    let readme = fs::read_to_string(icons.join("README.md")).unwrap();
    let without = readme
        .split("## Tools without a file")
        .nth(1)
        .and_then(|part| part.split("\n## ").next())
        .expect("the README has a section of tools without a file");
    let tool_icon = fs::read_to_string(app.join("ToolIcon.tsx")).unwrap();

    let mut missing = Vec::new();
    for tool in Catalog::builtin().tools() {
        let file = format!("{}.svg", tool.id);
        if icons.join(&file).exists() {
            if !tool_icon.contains(&format!("\"./icons/tools/{file}\"")) {
                missing.push(format!("ToolIcon.tsx does not import {file}"));
            }
            if !readme.contains(&format!("`{file}`")) {
                missing.push(format!("the README does not say where {file} came from"));
            }
        } else if !without.contains(&format!("\n- {}:", tool.id)) {
            missing.push(format!(
                "{} has no mark: add icons/tools/{file}, or say why under \"Tools without a file\"",
                tool.id
            ));
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}
