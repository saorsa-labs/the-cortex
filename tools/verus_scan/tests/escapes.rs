use verus_scan::check_source;

fn rejected(src: &str) -> bool {
    !check_source("hostile.rs", src).is_empty()
}

fn accepted(src: &str) -> bool {
    check_source("hostile.rs", src).is_empty()
}

#[test]
fn real_crate_is_accepted() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verified");
    let errs = verus_scan::check_tree(&root);
    assert!(errs.is_empty(), "{errs:?}");
}

#[test]
fn cfg_not_keep_ghost_is_rejected() {
    assert!(rejected(
        "#![cfg(not(verus_keep_ghost))]\nverus! { fn f() {} }\n"
    ));
}

#[test]
fn cfg_any_and_all_are_rejected() {
    assert!(rejected(
        "#[cfg(any(verus_keep_ghost))]\nverus! { fn f() {} }\n"
    ));
    assert!(rejected(
        "#[cfg(all(verus_keep_ghost))]\nverus! { fn f() {} }\n"
    ));
}

#[test]
fn cfg_macro_is_rejected() {
    assert!(rejected(
        "verus! { fn f() { let _ = cfg!(verus_keep_ghost); } }\n"
    ));
}

#[test]
fn cfg_attr_path_and_verifier_are_rejected() {
    assert!(rejected(
        "#![cfg_attr(verus_keep_ghost, path = \"hidden.rs\")]\nverus! { fn f() {} }\n"
    ));
    assert!(rejected(
        "#![cfg_attr(verus_keep_ghost, verifier(external))]\nverus! { fn f() {} }\n"
    ));
}

#[test]
fn include_with_space_is_rejected() {
    assert!(rejected("verus! { fn f() { include ! (\"other.rs\"); } }\n"));
}

#[test]
fn axiom_fn_does_not_parse() {
    assert!(rejected("verus! { axiom fn hidden(); }\n"));
}

#[test]
fn decreases_escape_is_rejected() {
    assert!(rejected(
        "verus! {\n#[verifier::exec_allows_no_decreases_clause]\nfn hidden() {}\n}\n"
    ));
}

#[test]
fn doc_comment_does_not_hide_the_next_item() {
    assert!(rejected(
        "#![doc = \"/*\"]\nverus! { fn f() { assume(false); } }\n// */\n"
    ));
}

#[test]
fn raw_c_string_does_not_hide_a_later_escape() {
    assert!(rejected(
        "verus! { fn f() { let _ = cr\"assume\"; assume(false); } }\n"
    ));
}

#[test]
fn assume_inside_a_real_comment_is_accepted() {
    assert!(accepted(
        "verus! {\nfn f() {\n// assume(false)\n/* assume(false) */\n}\n}\n"
    ));
}

#[test]
fn function_outside_verus_is_rejected() {
    assert!(rejected("fn cheat() {}\nverus! { fn f() {} }\n"));
}

#[test]
fn target_directory_is_not_scanned() {
    let dir = std::env::temp_dir().join(format!("verus-scan-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("target/debug")).unwrap();
    std::fs::write(dir.join("src/lib.rs"), "verus! { fn f() {} }\n").unwrap();
    std::fs::write(
        dir.join("target/debug/hidden.rs"),
        "fn cheat() { assume(false); }\n",
    )
    .unwrap();
    let errs = verus_scan::check_tree(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(errs.is_empty(), "{errs:?}");
}
