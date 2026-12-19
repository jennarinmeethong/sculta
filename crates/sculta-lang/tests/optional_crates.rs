//! `sculta-print` and `sculta-cad` are optional add-ons (see `docs/explanation/architecture.md`):
//! nothing else in the workspace may depend on them, and `sculta-core` depends on no sculta crate.

use std::path::Path;

fn manifest(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn optional_crates_stay_optional() {
    let workspace = manifest("Cargo.toml");
    let defaults = workspace
        .split_once("default-members = [")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(list, _)| list)
        .expect("default-members");
    for name in ["cli", "core", "lang", "mcp", "server", "wasm"] {
        let text = manifest(&format!("crates/sculta-{name}/Cargo.toml"));
        for optional in ["sculta-print", "sculta-cad"] {
            assert!(
                !text.contains(&format!("{optional} =")),
                "sculta-{name} depends on {optional}"
            );
        }
    }
    for optional in ["sculta-print", "sculta-cad"] {
        assert!(
            !defaults.contains(optional),
            "{optional} is a default member"
        );
    }
    let core = manifest("crates/sculta-core/Cargo.toml");
    assert!(!core.contains("path = \"../sculta-"), "{core}");
}
