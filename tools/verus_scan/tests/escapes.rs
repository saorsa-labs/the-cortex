use std::path::Path;

use verus_scan::check_source;

fn case(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../verus_fixtures/cases")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn real_crate_sources_are_accepted() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verified/src");
    let errs = verus_scan::check_sources(&src);
    assert!(errs.is_empty(), "{errs:?}");
}

#[test]
fn external_needs_the_scanner() {
    let errs = check_source("external.rs", &case("external.rs"));
    assert!(
        errs.iter().any(|err| err.contains("verifier::external")),
        "{errs:?}"
    );
}

#[test]
fn unsafe_needs_the_scanner() {
    let errs = check_source("unsafe_block.rs", &case("unsafe_block.rs"));
    assert!(errs.iter().any(|err| err.contains("unsafe")), "{errs:?}");
}
