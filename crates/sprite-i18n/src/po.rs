//! Catalogues de traduction au format PO (sous-ensemble : `msgid`,
//! `msgstr`, lignes de continuation, commentaires `#`) et littéraux Rust.
//!
//! Ce fichier est partagé par `sprite-i18n` (recherche à l'exécution) et
//! par `sprite-i18n-macros` (recherche à la compilation, `#[path]`).

/// Langues de traduction (le français est la langue source du code).
pub const TARGETS: [&str; 3] = ["en", "de", "es"];

/// Textes des catalogues d'une langue cible (`"en"`, `"de"`, `"es"`), un
/// par domaine (`app`, `core`, `hardware`, `formats`, `cli`).
pub fn sources(lang: &str) -> [&'static str; 5] {
    macro_rules! domains {
        ($l:literal) => {
            [
                include_str!(concat!("../../../i18n/", $l, "/app.po")),
                include_str!(concat!("../../../i18n/", $l, "/core.po")),
                include_str!(concat!("../../../i18n/", $l, "/hardware.po")),
                include_str!(concat!("../../../i18n/", $l, "/formats.po")),
                include_str!(concat!("../../../i18n/", $l, "/cli.po")),
            ]
        };
    }
    match lang {
        "en" => domains!("en"),
        "de" => domains!("de"),
        _ => domains!("es"),
    }
}

/// Déséchappe le contenu d'une chaîne PO ou Rust ordinaire : `\"`, `\\`,
/// `\n`, `\t`, `\r`, `\0`, `\u{…}`, et la continuation de ligne Rust (`\`
/// en fin de ligne : saut et blancs suivants supprimés).
pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('\n') => {
                while it.peek().is_some_and(|c| c.is_whitespace()) {
                    it.next();
                }
            }
            Some('u') => {
                let hex: String = it.by_ref().skip(1).take_while(|&c| c != '}').collect();
                if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(ch);
                }
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// Échappe un texte pour une chaîne PO (`\\`, `\"`, `\n`, `\t`).
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// Entrées `(msgid, msgstr)` d'un catalogue, dans l'ordre du fichier ; une
/// entrée non traduite a un `msgstr` vide.
pub fn parse(text: &str) -> Vec<(String, String)> {
    fn quoted(line: &str) -> Option<String> {
        let a = line.find('"')?;
        let b = line.rfind('"')?;
        (b > a).then(|| unescape(&line[a + 1..b]))
    }
    let mut out: Vec<(String, String)> = Vec::new();
    let mut in_str = false; // vrai : on complète le msgstr, sinon le msgid
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("msgid ") {
            out.push((quoted(rest).unwrap_or_default(), String::new()));
            in_str = false;
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            if let Some(last) = out.last_mut() {
                last.1 = quoted(rest).unwrap_or_default();
            }
            in_str = true;
        } else if line.starts_with('"')
            && let (Some(last), Some(more)) = (out.last_mut(), quoted(line))
        {
            if in_str {
                last.1.push_str(&more);
            } else {
                last.0.push_str(&more);
            }
        }
    }
    out
}

/// Champs de substitution d'une chaîne de format Rust (`{}`, `{n}`,
/// `{x:02X}`…), triés ; `{{` et `}}` sont ignorés. Deux textes
/// interchangeables dans `format!` ont les mêmes champs.
pub fn placeholders(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < b.len() {
        if b[i] == '{' {
            if b.get(i + 1) == Some(&'{') {
                i += 2;
                continue;
            }
            let end = (i..b.len()).find(|&k| b[k] == '}').unwrap_or(b.len() - 1);
            out.push(b[i..=end].iter().collect());
            i = end + 1;
        } else {
            i += 1;
        }
    }
    out.sort();
    out
}

/// Valeur du littéral chaîne Rust qui commence en tête de `src` (`"…"`,
/// `r"…"`, `r#"…"#`) et longueur consommée ; `None` si `src` ne commence
/// pas par un littéral chaîne.
pub fn rust_literal(src: &str) -> Option<(String, usize)> {
    if let Some(rest) = src.strip_prefix('r') {
        let hashes = rest.chars().take_while(|&c| c == '#').count();
        let body = rest[hashes..].strip_prefix('"')?;
        let close = format!("\"{}", "#".repeat(hashes));
        let end = body.find(&close)?;
        return Some((body[..end].to_owned(), 1 + hashes + 1 + end + close.len()));
    }
    let body = src.strip_prefix('"')?;
    let mut escaped = false;
    for (i, c) in body.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return Some((unescape(&body[..i]), i + 2)),
            _ => escaped = false,
        }
    }
    None
}
