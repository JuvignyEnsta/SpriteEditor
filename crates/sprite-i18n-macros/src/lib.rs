//! Macro procédurale [`tr!`] de `sprite-i18n`.
//!
//! `tr!("texte {n}", args…)` s'emploie comme `format!` avec un littéral
//! **français**. À la compilation, la macro cherche ce texte dans les
//! catalogues `i18n/<langue>/*.po` et produit un `match` sur la langue
//! courante dont chaque branche est un `format!` : les traductions sont
//! donc vérifiées par le compilateur comme l'original (champs, captures).
//! Une traduction absente laisse le texte français ; une traduction dont
//! les champs `{…}` diffèrent de l'original est une erreur de compilation.

#![allow(missing_docs)]

#[path = "../../sprite-i18n/src/po.rs"]
#[allow(dead_code)]
mod po;

use proc_macro::{Delimiter, Group, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};
use std::collections::HashMap;
use std::sync::OnceLock;

fn tables() -> &'static [HashMap<String, String>; 3] {
    static T: OnceLock<[HashMap<String, String>; 3]> = OnceLock::new();
    T.get_or_init(|| {
        po::TARGETS.map(|l| {
            po::sources(l)
                .iter()
                .flat_map(|text| po::parse(text))
                .filter(|(id, tr)| !id.is_empty() && !tr.is_empty())
                .collect()
        })
    })
}

fn error(msg: &str, span: Span) -> TokenStream {
    let mut lit = Literal::string(msg);
    lit.set_span(span);
    let mut call = TokenStream::new();
    call.extend([TokenTree::Literal(lit)]);
    let mut out = TokenStream::new();
    let mut bang = Punct::new('!', Spacing::Alone);
    bang.set_span(span);
    out.extend([
        TokenTree::Ident(Ident::new("compile_error", span)),
        TokenTree::Punct(bang),
        TokenTree::Group(Group::new(Delimiter::Parenthesis, call)),
    ]);
    out
}

/// `::std::format!(<lit>, <rest>)`.
fn format_call(text: &str, span: Span, rest: &[TokenTree]) -> TokenStream {
    let mut lit = Literal::string(text);
    lit.set_span(span);
    let mut args = TokenStream::new();
    args.extend([TokenTree::Literal(lit)]);
    args.extend(rest.iter().cloned());
    let mut out: TokenStream = "::std::format!".parse().unwrap_or_default();
    out.extend([TokenTree::Group(Group::new(Delimiter::Parenthesis, args))]);
    out
}

/// Comme `format!`, traduit dans la langue courante (voir la
/// documentation du crate `sprite-i18n`).
#[proc_macro]
pub fn tr(input: TokenStream) -> TokenStream {
    let tokens: Vec<TokenTree> = input.into_iter().collect();
    let Some(TokenTree::Literal(first)) = tokens.first() else {
        return error(
            "tr! : le premier argument doit être un littéral chaîne",
            Span::call_site(),
        );
    };
    let span = first.span();
    let Some((source, _)) = po::rust_literal(&first.to_string()) else {
        return error(
            "tr! : le premier argument doit être un littéral chaîne",
            span,
        );
    };
    let rest = &tokens[1..];
    let fields = po::placeholders(&source);
    let mut arms = TokenStream::new();
    for (code, variant) in [("fr", "Fr"), ("en", "En"), ("de", "De"), ("es", "Es")] {
        let text = match po::TARGETS.iter().position(|&l| l == code) {
            None => source.clone(),
            Some(i) => match tables()[i].get(&source) {
                Some(tr) if po::placeholders(tr) != fields => {
                    return error(
                        &format!(
                            "tr! : la traduction « {code} » n'a pas les mêmes champs que l'original : {tr}"
                        ),
                        span,
                    );
                }
                Some(tr) => tr.clone(),
                None => source.clone(),
            },
        };
        arms.extend(
            format!("::sprite_i18n::Lang::{variant} =>")
                .parse::<TokenStream>()
                .unwrap_or_default(),
        );
        arms.extend(format_call(&text, span, rest));
        arms.extend([TokenTree::Punct(Punct::new(',', Spacing::Alone))]);
    }
    let mut out: TokenStream = "match ::sprite_i18n::lang()".parse().unwrap_or_default();
    out.extend([TokenTree::Group(Group::new(Delimiter::Brace, arms))]);
    out
}
