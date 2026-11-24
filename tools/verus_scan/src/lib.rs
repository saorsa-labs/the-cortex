//! AST allowlist for the verified crate. A file that does not parse is rejected.

use std::path::Path;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::{Attribute, Item, Macro, visit::Visit};

const VERIFIER_ALLOW: &[&str] = &[];

pub fn check_source(name: &str, src: &str) -> Vec<String> {
    let file = match syn::parse_file(src) {
        Ok(file) => file,
        Err(err) => return vec![format!("{name}: parse error: {err}")],
    };
    let mut errs = Vec::new();
    for attr in &file.attrs {
        check_attribute(name, attr, &mut errs);
    }
    for item in &file.items {
        match item {
            Item::Use(item) => {
                for attr in &item.attrs {
                    check_attribute(name, attr, &mut errs);
                }
            }
            Item::Macro(item) if is_verus(&item.mac) => {
                for attr in &item.attrs {
                    check_attribute(name, attr, &mut errs);
                }
                walk_tokens(name, item.mac.tokens.clone(), &mut errs);
            }
            _ => errs.push(format!("{name}: non-trivial code outside verus!")),
        }
    }
    let mut visitor = Walker { name, errs: &mut errs };
    visitor.visit_file(&file);
    errs
}

struct Walker<'a> {
    name: &'a str,
    errs: &'a mut Vec<String>,
}

impl Visit<'_> for Walker<'_> {
    fn visit_attribute(&mut self, attr: &Attribute) {
        check_attribute(self.name, attr, self.errs);
        syn::visit::visit_attribute(self, attr);
    }

    fn visit_macro(&mut self, mac: &Macro) {
        let name = last_ident(&mac.path);
        if matches!(
            name.as_str(),
            "include" | "include_str" | "include_bytes" | "cfg" | "assume" | "admit"
                | "assume_specification"
        ) {
            self.errs
                .push(format!("{}: forbidden macro {name}", self.name));
        }
        walk_tokens(self.name, mac.tokens.clone(), self.errs);
        syn::visit::visit_macro(self, mac);
    }
}

fn is_verus(mac: &Macro) -> bool {
    last_ident(&mac.path) == "verus"
}

fn last_ident(path: &syn::Path) -> String {
    path.segments
        .last()
        .map(|seg| seg.ident.to_string())
        .unwrap_or_default()
}

fn check_attribute(name: &str, attr: &Attribute, errs: &mut Vec<String>) {
    let parts: Vec<String> = attr
        .path()
        .segments
        .iter()
        .map(|seg| seg.ident.to_string())
        .collect();
    let head = parts.first().map(String::as_str).unwrap_or("");
    match head {
        "cfg" | "cfg_attr" | "path" => {
            errs.push(format!("{name}: forbidden attribute {head}"));
        }
        "verifier" => {
            let rest = parts.get(1).map(String::as_str).unwrap_or("");
            if !VERIFIER_ALLOW.contains(&rest) {
                errs.push(format!("{name}: forbidden verifier attribute"));
            }
        }
        "exec_allows_no_decreases_clause" => {
            errs.push(format!("{name}: forbidden attribute {head}"));
        }
        _ => {}
    }
}

fn walk_tokens(name: &str, tokens: TokenStream, errs: &mut Vec<String>) {
    let toks: Vec<TokenTree> = tokens.into_iter().collect();
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            TokenTree::Group(group) => {
                walk_tokens(name, group.stream(), errs);
            }
            TokenTree::Punct(punct) if punct.as_char() == '#' => {
                let mut j = i + 1;
                if j < toks.len() && is_bang(&toks[j]) {
                    j += 1;
                }
                if let Some(TokenTree::Group(group)) = toks.get(j) {
                    if group.delimiter() == Delimiter::Bracket {
                        check_attr_tokens(name, group.stream(), errs);
                        walk_tokens(name, group.stream(), errs);
                    }
                }
            }
            TokenTree::Ident(ident) => {
                note_ident(name, ident.to_string().as_str(), toks.get(i + 1), errs);
            }
            TokenTree::Literal(_) | TokenTree::Punct(_) => {}
        }
        i += 1;
    }
}

fn note_ident(name: &str, ident: &str, next: Option<&TokenTree>, errs: &mut Vec<String>) {
    match ident {
        "cfg" | "cfg_attr" => errs.push(format!("{name}: forbidden {ident}")),
        "assume" | "admit" | "assume_specification" => {
            errs.push(format!("{name}: forbidden {ident}"));
        }
        "include" | "include_str" | "include_bytes" if next.is_some_and(is_bang) => {
            errs.push(format!("{name}: forbidden {ident}!"));
        }
        "axiom" if next.is_some_and(|tok| is_ident(tok, "fn")) => {
            errs.push(format!("{name}: forbidden axiom fn"));
        }
        "exec_allows_no_decreases_clause" => {
            errs.push(format!("{name}: forbidden {ident}"));
        }
        _ => {}
    }
}

fn check_attr_tokens(name: &str, tokens: TokenStream, errs: &mut Vec<String>) {
    let mut toks = tokens.into_iter();
    let Some(first) = toks.next() else {
        return;
    };
    let TokenTree::Ident(ident) = first else {
        return;
    };
    let head = ident.to_string();
    match head.as_str() {
        "cfg" | "cfg_attr" | "path" | "exec_allows_no_decreases_clause" => {
            errs.push(format!("{name}: forbidden attribute {head}"));
        }
        "verifier" => {
            let mut rest = String::new();
            for tok in toks.by_ref().take(2) {
                if let TokenTree::Ident(id) = tok {
                    rest = id.to_string();
                }
            }
            if !VERIFIER_ALLOW.contains(&rest.as_str()) {
                errs.push(format!("{name}: forbidden verifier attribute"));
            }
        }
        _ => {}
    }
}

fn is_bang(tok: &TokenTree) -> bool {
    matches!(tok, TokenTree::Punct(p) if p.as_char() == '!')
}

fn is_ident(tok: &TokenTree, name: &str) -> bool {
    matches!(tok, TokenTree::Ident(id) if id == name)
}

pub fn check_path(path: &Path) -> Vec<String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => return vec![format!("{}: {err}", path.display())],
    };
    check_source(&path.display().to_string(), &text)
}

pub fn check_tree(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect(root, &mut files);
    files.sort();
    let mut errs = Vec::new();
    if files.is_empty() {
        errs.push(format!("no Rust sources under {}", root.display()));
        return errs;
    }
    for path in files {
        errs.extend(check_path(&path));
    }
    errs
}

fn collect(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.file_name().and_then(|n| n.to_str()) == Some("target") {
            continue;
        }
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

