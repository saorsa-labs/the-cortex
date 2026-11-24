use std::path::Path;

use verus_scan::check_source;

fn rejected(src: &str) -> bool {
    !check_source("hostile.rs", src).is_empty()
}

fn accepted(src: &str) -> bool {
    check_source("hostile.rs", src).is_empty()
}

fn base() -> String {
    "use vstd::prelude::*;\nverus! {\n".to_string()
}

#[test]
fn real_crate_sources_are_accepted() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verified/src");
    let errs = verus_scan::check_sources(&src);
    assert!(errs.is_empty(), "{errs:?}");
}

#[test]
fn source_under_a_directory_named_target_is_scanned() {
    let dir = std::env::temp_dir().join(format!("verus-src-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("target")).unwrap();
    std::fs::write(dir.join("lib.rs"), "use vstd::prelude::*;\nverus! { fn f() {} }\n").unwrap();
    std::fs::write(
        dir.join("target/hidden.rs"),
        "fn cheat() {}\nverus! { fn f() {} }\n",
    )
    .unwrap();
    let errs = verus_scan::check_sources(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!errs.is_empty(), "a source file named under target was skipped");
}

#[test]
fn raw_cfg_and_raw_path_are_rejected() {
    assert!(rejected(
        "#![r#cfg(not(verus_keep_ghost))]\nuse vstd::prelude::*;\nverus! { fn f() {} }\n"
    ));
    assert!(rejected(
        "#![r#path = \"hidden.rs\"]\nuse vstd::prelude::*;\nverus! { fn f() {} }\n"
    ));
}

#[test]
fn raw_include_is_rejected() {
    assert!(rejected(&format!(
        "{} fn f() {{ r#include!(\"other.rs\"); }} }}\n",
        base()
    )));
}

#[test]
fn use_renames_are_rejected() {
    assert!(rejected(
        "use core::include as verus;\nverus! { fn f() {} }\n"
    ));
    assert!(rejected(
        "use vstd::prelude::assume as ok;\nverus! { fn f() { ok(false); } }\n"
    ));
}

#[test]
fn leading_colon_verifier_is_rejected() {
    assert!(rejected(&format!(
        "{} #[::verifier::external]\n fn hidden() {{}} }}\n",
        base()
    )));
}

#[test]
fn verus_internal_and_verus_verify_are_rejected() {
    assert!(rejected(&format!(
        "{} #[verus::internal(external)]\n fn hidden() {{}} }}\n",
        base()
    )));
    assert!(rejected(&format!(
        "{} #[verus_verify(external_body)]\n fn hidden() {{}} }}\n",
        base()
    )));
}

#[test]
fn cfg_forms_are_rejected() {
    assert!(rejected(
        "#![cfg(not(verus_keep_ghost))]\nuse vstd::prelude::*;\nverus! { fn f() {} }\n"
    ));
    assert!(rejected(
        "#[cfg(any(verus_keep_ghost))]\nuse vstd::prelude::*;\nverus! { fn f() {} }\n"
    ));
    assert!(rejected(
        "#[cfg(all(verus_keep_ghost))]\nuse vstd::prelude::*;\nverus! { fn f() {} }\n"
    ));
    assert!(rejected(&format!(
        "{} fn f() {{ let _ = cfg!(verus_keep_ghost); }} }}\n",
        base()
    )));
    assert!(rejected(
        "#![cfg_attr(verus_keep_ghost, path = \"hidden.rs\")]\nuse vstd::prelude::*;\nverus! { fn f() {} }\n"
    ));
    assert!(rejected(
        "#![cfg_attr(verus_keep_ghost, verifier(external))]\nuse vstd::prelude::*;\nverus! { fn f() {} }\n"
    ));
}

#[test]
fn include_with_space_is_rejected() {
    assert!(rejected(&format!(
        "{} fn f() {{ include ! (\"other.rs\"); }} }}\n",
        base()
    )));
}

#[test]
fn axiom_fn_is_rejected() {
    assert!(rejected(&format!("{} axiom fn hidden(); }}\n", base())));
}

#[test]
fn decreases_escape_is_rejected() {
    assert!(rejected(&format!(
        "{} #[verifier::exec_allows_no_decreases_clause]\n fn hidden() {{}} }}\n",
        base()
    )));
}

#[test]
fn doc_comment_does_not_hide_assume() {
    assert!(rejected(
        "#![doc = \"/*\"]\nuse vstd::prelude::*;\nverus! { fn f() { assume(false); } }\n// */\n"
    ));
}

#[test]
fn raw_c_string_does_not_hide_assume() {
    assert!(rejected(&format!(
        "{} fn f() {{ let _ = cr\"assume\"; assume(false); }} }}\n",
        base()
    )));
}

#[test]
fn assume_inside_a_real_comment_is_accepted() {
    assert!(accepted(&format!(
        "{} fn f() {{\n// assume(false)\n/* assume(false) */\n}} }}\n",
        base()
    )));
}

#[test]
fn function_outside_verus_is_rejected() {
    assert!(rejected(
        "fn cheat() {}\nuse vstd::prelude::*;\nverus! { fn f() {} }\n"
    ));
}

#[test]
fn macro_rules_attribute_is_rejected_after_expansion() {
    assert!(rejected(
        "macro_rules! hide {\n    () => { #[verifier::external] fn hidden() {} };\n}\nhide!();\n"
    ));
    let dir = std::env::temp_dir().join(format!("verus-macro-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("lib.rs");
    std::fs::write(
        &src,
        "macro_rules! hide {\n    () => { #[must_use] fn hidden() {} };\n}\nhide!();\n",
    )
    .unwrap();
    let expanded = verus_scan::expand_rustc(&src).expect("rustc expansion");
    let errs = verus_scan::check_expanded("macro_rules", &expanded);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        errs.iter().any(|err| err.contains("must_use")),
        "expanded attribute was accepted: {expanded}\n{errs:?}"
    );
}

#[test]
fn include_is_inlined_and_then_rejected() {
    assert!(rejected("include!(\"hidden.rs\");\n"));
    let dir = std::env::temp_dir().join(format!("verus-include-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("lib.rs");
    std::fs::write(&src, "include!(\"hidden.rs\");\n").unwrap();
    std::fs::write(&dir.join("hidden.rs"), "#[must_use]\nfn hidden() {}\n").unwrap();
    let expanded = verus_scan::expand_rustc(&src).expect("rustc expansion");
    let errs = verus_scan::check_expanded("include", &expanded);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        errs.iter().any(|err| err.contains("must_use")),
        "included attribute was not visible: {expanded}\n{errs:?}"
    );
}

#[test]
fn real_expansion_is_on_the_allowlist() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verified");
    let errs = verus_scan::check_expanded_crate(&root);
    assert!(errs.is_empty(), "{errs:?}");
}
