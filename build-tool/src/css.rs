//! CSS source handling: `@sel(name)` substitution from selectors.toml and a
//! small, string-safe minifier.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Named selectors from selectors.toml. A value is a string or a list of
/// strings (joined with ", ").
pub struct Selectors {
    pub map: BTreeMap<String, String>,
}

impl Selectors {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let table: toml::Table = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut map = BTreeMap::new();
        let mut errors = Vec::new();
        for (section, value) in &table {
            let Some(group) = value.as_table() else {
                errors.push(format!("selectors.toml: `{section}` must be a [section] of name = \"selector\" entries"));
                continue;
            };
            for (name, v) in group {
                let full = format!("{section}.{name}");
                let joined = match v {
                    toml::Value::String(s) => s.trim().to_string(),
                    toml::Value::Array(items) => {
                        let parts: Option<Vec<&str>> = items.iter().map(|i| i.as_str().map(str::trim)).collect();
                        match parts {
                            Some(p) => p.join(","),
                            None => {
                                errors.push(format!("selectors.toml: {full}: list items must be strings"));
                                continue;
                            }
                        }
                    }
                    _ => {
                        errors.push(format!("selectors.toml: {full}: must be a string or a list of strings"));
                        continue;
                    }
                };
                if let Err(e) = check_selector(&joined) {
                    errors.push(format!("selectors.toml: {full}: {e}"));
                }
                map.insert(full, joined);
            }
        }
        if errors.is_empty() { Ok(Self { map }) } else { Err(errors.join("\n")) }
    }
}

/// Cheap sanity check: balanced brackets/quotes and no rule syntax.
fn check_selector(s: &str) -> Result<(), String> {
    if s.is_empty() {
        return Err("empty selector".into());
    }
    if s.contains(['{', '}', ';']) {
        return Err(format!("`{s}` contains {{, }} or ; (selectors only, no rules)"));
    }
    let mut depth_paren = 0i32;
    let mut depth_brack = 0i32;
    let mut quote: Option<char> = None;
    for ch in s.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None => match ch {
                '"' | '\'' => quote = Some(ch),
                '(' => depth_paren += 1,
                ')' => depth_paren -= 1,
                '[' => depth_brack += 1,
                ']' => depth_brack -= 1,
                _ => {}
            },
        }
        if depth_paren < 0 || depth_brack < 0 {
            return Err(format!("`{s}` has an unmatched closing bracket"));
        }
    }
    if quote.is_some() || depth_paren != 0 || depth_brack != 0 {
        return Err(format!("`{s}` has unbalanced brackets or quotes"));
    }
    Ok(())
}

/// Replaces every `@sel(section.name)` in `src`. Unknown names are errors
/// (reported with file and line); used names are added to `used`.
pub fn substitute(file: &str, src: &str, sel: &Selectors, used: &mut BTreeSet<String>, errors: &mut Vec<String>) -> String {
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(i) = rest.find("@sel(") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 5..];
        let Some(end) = after.find(')') else {
            errors.push(format!("{file}: unclosed @sel("));
            return out;
        };
        let name = after[..end].trim();
        match sel.map.get(name) {
            Some(s) => {
                out.push_str(s);
                used.insert(name.to_string());
            }
            None => {
                let line = src[..src.len() - rest.len() + i].matches('\n').count() + 1;
                errors.push(format!("{file}:{line}: unknown selector @sel({name}) - add it to selectors.toml"));
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Minifies CSS: drops comments, collapses whitespace and removes it around
/// punctuation where that is always safe. Strings are copied untouched.
pub fn minify(src: &str) -> String {
    let b: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut pending_space = false;
    const TIGHT: &[char] = &['{', '}', ';', ',', '>', ':'];
    while i < b.len() {
        let c = b[i];
        if c == '/' && b.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == '*' && b[i + 1] == '/') {
                i += 1;
            }
            i += 2;
            pending_space = true;
            continue;
        }
        if c.is_whitespace() {
            pending_space = true;
            i += 1;
            continue;
        }
        if pending_space {
            let prev = out.chars().last();
            // Keep a space only between two "word" tokens. ':' is kept tight only
            // after it (spaces before ':' matter in selectors like `a :hover`).
            let drop = match prev {
                None => true,
                Some(p) => TIGHT.contains(&p) || matches!(c, '{' | '}' | ';' | ',' | '>' | '!' | ')') || (p == '(' ),
            };
            if !drop {
                out.push(' ');
            }
            pending_space = false;
        }
        if c == '"' || c == '\'' {
            out.push(c);
            i += 1;
            while i < b.len() {
                out.push(b[i]);
                if b[i] == '\\' && i + 1 < b.len() {
                    out.push(b[i + 1]);
                    i += 2;
                    continue;
                }
                if b[i] == c {
                    break;
                }
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == '}' && out.ends_with(';') {
            out.pop();
        }
        out.push(c);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minify_keeps_meaning() {
        let src = "/* x */ a :hover , b > c {\n  color: red ;\n  width: calc(1px + 2px) !important;\n  content: \"a  ;  b\";\n}\n";
        assert_eq!(minify(src), "a :hover,b>c{color:red;width:calc(1px + 2px)!important;content:\"a  ;  b\"}");
    }

    #[test]
    fn unknown_selector_is_an_error() {
        let sel = Selectors { map: [("nav.top".to_string(), "#top".to_string())].into() };
        let mut used = BTreeSet::new();
        let mut errors = Vec::new();
        let out = substitute("x.css", "@sel(nav.top){}\n@sel(nav.nope){}", &sel, &mut used, &mut errors);
        assert_eq!(out, "#top{}\n{}");
        assert_eq!(errors.len(), 1);
        assert!(errors[0].starts_with("x.css:2:"));
    }

    #[test]
    fn selector_checks() {
        assert!(check_selector("a[b=\"(\"]").is_ok());
        assert!(check_selector("a(").is_err());
        assert!(check_selector("a{}").is_err());
    }
}
