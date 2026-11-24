//! Allowlist check for `verified/src` and for rustc's expanded crate.
//!
//! A file that does not parse is rejected. Raw identifiers are read with
//! `unraw`, so `r#cfg` is `cfg`. Attributes and macros are accepted only when
//! their path is on the allowlist.

use std::path::{Path, PathBuf};
use std::process::Command;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::ext::IdentExt;
use syn::visit::Visit;
use syn::{Attribute, Item, Macro, UseTree};

const SOURCE_ATTRS: &[&str] = &["allow", "doc", "trigger"];
const EXPANDED_ATTRS: &[&str] = &["allow", "doc", "feature", "prelude_import"];
const PROOF_FORMS: &[&str] = &["admit", "assume", "assume_specification", "axiom"];

pub fn check_source(name: &str, src: &str) -> Vec<String> {
    let file = match syn::parse_file(src) {
        Ok(file) => file,
        Err(err) => return vec![format!("{name}: parse error: {err}")],
    };
    let mut errs = Vec::new();
    for attr in &file.attrs {
        allow_attr(name, attr, SOURCE_ATTRS, &mut errs);
    }
    for item in &file.items {
        match item {
            Item::Use(item) => {
                for attr in &item.attrs {
                    allow_attr(name, attr, SOURCE_ATTRS, &mut errs);
                }
                check_use(name, &item.tree, &mut errs);
            }
            Item::Macro(item) if is_verus(&item.mac) => {
                for attr in &item.attrs {
                    allow_attr(name, attr, SOURCE_ATTRS, &mut errs);
                }
                walk_tokens(name, item.mac.tokens.clone(), &mut errs);
            }
            _ => errs.push(format!("{name}: item is not on the allowlist")),
        }
    }
    errs
}

pub fn check_expanded(name: &str, src: &str) -> Vec<String> {
    let file = match syn::parse_file(src) {
        Ok(file) => file,
        Err(err) => return vec![format!("{name}: expanded parse error: {err}")],
    };
    let mut errs = Vec::new();
    let mut walker = Expanded { name, errs: &mut errs };
    walker.visit_file(&file);
    errs
}

pub fn check_sources(dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect_rs(dir, &mut files);
    files.sort();
    if files.is_empty() {
        return vec![format!("no Rust sources under {}", dir.display())];
    }
    let mut errs = Vec::new();
    for path in files {
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                errs.push(format!("{}: {err}", path.display()));
                continue;
            }
        };
        errs.extend(check_source(&path.display().to_string(), &text));
    }
    errs
}

pub fn check_expanded_crate(dir: &Path) -> Vec<String> {
    match expand_crate(dir) {
        Ok(src) => check_expanded("expanded", &src),
        Err(err) => vec![format!("expansion failed: {err}")],
    }
}

struct Expanded<'a> {
    name: &'a str,
    errs: &'a mut Vec<String>,
}

impl Visit<'_> for Expanded<'_> {
    fn visit_attribute(&mut self, attr: &Attribute) {
        allow_attr(self.name, attr, EXPANDED_ATTRS, self.errs);
        syn::visit::visit_attribute(self, attr);
    }

    fn visit_item_macro(&mut self, item: &syn::ItemMacro) {
        let name = path_key(&item.mac.path);
        self.errs
            .push(format!("{}: macro {name} is not on the allowlist", self.name));
    }

    fn visit_macro(&mut self, mac: &Macro) {
        let name = path_key(&mac.path);
        self.errs
            .push(format!("{}: macro {name} is not on the allowlist", self.name));
    }
}

fn allow_attr(name: &str, attr: &Attribute, allow: &[&str], errs: &mut Vec<String>) {
    let key = path_key(attr.path());
    if !allow.contains(&key.as_str()) {
        errs.push(format!("{name}: attribute {key} is not on the allowlist"));
    }
}

fn path_key(path: &syn::Path) -> String {
    path.segments
        .iter()
        .map(|seg| seg.ident.unraw().to_string())
        .collect::<Vec<_>>()
        .join("::")
}

fn is_verus(mac: &Macro) -> bool {
    path_key(&mac.path) == "verus"
}

fn check_use(name: &str, tree: &UseTree, errs: &mut Vec<String>) {
    match tree {
        UseTree::Rename(tree) => errs.push(format!(
            "{name}: use rename `{} as {}` is not on the allowlist",
            tree.ident.unraw(),
            tree.rename.unraw()
        )),
        UseTree::Path(tree) => check_use(name, &tree.tree, errs),
        UseTree::Group(tree) => {
            for item in &tree.items {
                check_use(name, item, errs);
            }
        }
        UseTree::Name(_) | UseTree::Glob(_) => {}
    }
}

fn walk_tokens(name: &str, tokens: TokenStream, errs: &mut Vec<String>) {
    let toks: Vec<TokenTree> = tokens.into_iter().collect();
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            TokenTree::Group(group) => walk_tokens(name, group.stream(), errs),
            TokenTree::Punct(punct) if punct.as_char() == '#' => {
                let mut j = i + 1;
                if j < toks.len() && is_bang(&toks[j]) {
                    j += 1;
                }
                if let Some(TokenTree::Group(group)) = toks.get(j) {
                    if group.delimiter() == Delimiter::Bracket {
                        allow_attr_tokens(name, group.stream(), errs);
                        walk_tokens(name, group.stream(), errs);
                    }
                }
            }
            TokenTree::Ident(ident) => {
                let bare = ident.to_string();
                let bare = bare.strip_prefix("r#").unwrap_or(&bare);
                if PROOF_FORMS.contains(&bare) {
                    errs.push(format!("{name}: proof form {bare} is not on the allowlist"));
                }
                if toks.get(i + 1).is_some_and(is_bang) {
                    errs.push(format!("{name}: macro {bare} is not on the allowlist"));
                }
            }
            TokenTree::Literal(_) | TokenTree::Punct(_) => {}
        }
        i += 1;
    }
}

fn allow_attr_tokens(name: &str, tokens: TokenStream, errs: &mut Vec<String>) {
    match syn::parse2::<syn::Meta>(tokens) {
        Ok(meta) => {
            let key = path_key(meta.path());
            if !SOURCE_ATTRS.contains(&key.as_str()) {
                errs.push(format!("{name}: attribute {key} is not on the allowlist"));
            }
        }
        Err(err) => errs.push(format!("{name}: attribute parse error: {err}")),
    }
}

fn is_bang(tok: &TokenTree) -> bool {
    matches!(tok, TokenTree::Punct(punct) if punct.as_char() == '!')
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

pub fn expand_crate(dir: &Path) -> Result<String, String> {
    let output = Command::new("cargo")
        .args(["rustc", "--locked", "--profile", "dev", "--", "-Zunpretty=expanded"])
        .current_dir(dir)
        .env("RUSTC_BOOTSTRAP", "1")
        .output()
        .map_err(|err| err.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    String::from_utf8(output.stdout).map_err(|err| err.to_string())
}

/// Expand one file with the pinned toolchain. Used by the bypass fixtures.
pub fn expand_rustc(path: &Path) -> Result<String, String> {
    let output = Command::new("rustup")
        .args([
            "run",
            "1.99.1",
            "rustc",
            "-Zunpretty=expanded",
            "--edition",
            "2021",
        ])
        .arg(path)
        .env("RUSTC_BOOTSTRAP", "1")
        .output()
        .map_err(|err| err.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    String::from_utf8(output.stdout).map_err(|err| err.to_string())
}

