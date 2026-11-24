//! Narrow checks for the two escapes pinned Verus accepts with `--no-cheating`.
//!
//! `--no-cheating` does not reject `#[verifier::external]` or an `unsafe`
//! block. Everything else in the negative suite is left to Verus.

use std::path::Path;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::ext::IdentExt;
use syn::visit::Visit;
use syn::{Attribute, Expr, Macro};

pub fn check_source(name: &str, src: &str) -> Vec<String> {
    let file = match syn::parse_file(src) {
        Ok(file) => file,
        Err(err) => return vec![format!("{name}: parse error: {err}")],
    };
    let mut errs = Vec::new();
    let mut walker = Walker { name, errs: &mut errs };
    walker.visit_file(&file);
    errs
}

pub fn check_sources(dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect(dir, &mut files);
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

struct Walker<'a> {
    name: &'a str,
    errs: &'a mut Vec<String>,
}

impl Visit<'_> for Walker<'_> {
    fn visit_attribute(&mut self, attr: &Attribute) {
        if path_key(attr.path()) == "verifier::external" {
            self.errs.push(format!(
                "{}: #[verifier::external] is not rejected by --no-cheating",
                self.name
            ));
        }
        syn::visit::visit_attribute(self, attr);
    }

    fn visit_expr(&mut self, expr: &Expr) {
        if matches!(expr, Expr::Unsafe(_)) {
            self.errs.push(format!(
                "{}: unsafe is not rejected by --no-cheating",
                self.name
            ));
        }
        syn::visit::visit_expr(self, expr);
    }

    fn visit_macro(&mut self, mac: &Macro) {
        if path_key(&mac.path) == "verus" {
            walk_tokens(self.name, mac.tokens.clone(), self.errs);
        }
        syn::visit::visit_macro(self, mac);
    }
}

fn path_key(path: &syn::Path) -> String {
    path.segments
        .iter()
        .map(|seg| seg.ident.unraw().to_string())
        .collect::<Vec<_>>()
        .join("::")
}

fn walk_tokens(name: &str, tokens: TokenStream, errs: &mut Vec<String>) {
    let toks: Vec<TokenTree> = tokens.into_iter().collect();
    for (i, tok) in toks.iter().enumerate() {
        match tok {
            TokenTree::Group(group) => walk_tokens(name, group.stream(), errs),
            TokenTree::Ident(ident) if bare(ident) == "unsafe" => {
                errs.push(format!("{name}: unsafe is not rejected by --no-cheating"));
            }
            TokenTree::Punct(punct) if punct.as_char() == '#' => {
                let mut j = i + 1;
                if toks.get(j).is_some_and(is_bang) {
                    j += 1;
                }
                if let Some(TokenTree::Group(group)) = toks.get(j) {
                    if group.delimiter() == Delimiter::Bracket {
                        if attribute_key(group.stream()) == Some("verifier::external".to_string()) {
                            errs.push(format!(
                                "{name}: #[verifier::external] is not rejected by --no-cheating"
                            ));
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn attribute_key(tokens: TokenStream) -> Option<String> {
    let meta = syn::parse2::<syn::Meta>(tokens).ok()?;
    Some(path_key(meta.path()))
}

fn bare(ident: &proc_macro2::Ident) -> String {
    let text = ident.to_string();
    text.strip_prefix("r#").unwrap_or(&text).to_string()
}

fn is_bang(tok: &TokenTree) -> bool {
    matches!(tok, TokenTree::Punct(punct) if punct.as_char() == '!')
}

fn collect(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}
