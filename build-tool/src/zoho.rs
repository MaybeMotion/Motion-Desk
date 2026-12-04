//! Zoho Desk is themed through ~7,000 CSS custom properties (`--zdt_*`,
//! `--dot_*`, `--zd_*` ...) declared inside `@layer dot-variables.*`. This
//! module reads a snapshot of Zoho's own stylesheets (zoho/css/*.css), works
//! out what every colour variable is *for* (background, text, border, accent,
//! hover ...) from its name and its light-mode colour, and emits rules that
//! point each one at the matching `--md-*` Motion token.
//!
//! Because Zoho's declarations are in cascade layers and ours are not, ours
//! win without !important or specificity tricks. Rules are wrapped in :where()
//! so their specificity is zero.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use serde::Deserialize;

/// zoho-map.toml: manual corrections to the automatic classification.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MapCfg {
    /// Exact variable name -> role (or "keep" to leave Zoho's colour).
    pub force: BTreeMap<String, String>,
    /// Substring rules applied before the automatic ones: pattern -> role/"keep".
    pub contains: BTreeMap<String, String>,
}

pub const ROLES: &[&str] = &[
    "bg", "surface", "surface-hover", "elevated", "input", "hover", "pressed", "text", "text-muted", "text-faint",
    "accent", "accent-hover", "accent-pressed", "accent-soft", "accent-ring", "on-accent", "sel", "sel-hover",
    "sel-text", "sel-text-muted", "border", "border-strong", "danger", "danger-soft", "success", "success-soft",
    "glass", "scroll", "scroll-hover", "tooltip", "tooltip-text",
];

/// One custom-property declaration found in Zoho's CSS.
struct Decl {
    selector: String,
    value: String,
    layered: bool,
    /// From Zoho's dark mode (or a dark-only stylesheet): classified with
    /// the dark rules, and only used when no light value exists.
    dark: bool,
}

pub struct Output {
    pub css: String,
    pub mapped: usize,
    pub candidates: usize,
    pub by_role: BTreeMap<String, usize>,
    pub unresolved: usize,
    /// Component variables left to Zoho because their variants disagree.
    pub split: usize,
    pub warnings: Vec<String>,
}

/// Selector texts that belong to a Zoho mode/theme we don't take values from
/// (we classify by the default light/blue look; names are the same in all modes).
fn is_alt_mode(sel: &str) -> bool {
    const ALT: &[&str] = &[
        "data-desk-mode=dark", "data-desk-mode=\"dark\"", "data-desk-mode=pureDark", "data-desk-mode=\"pureDark\"",
        // The help centre / Knowledge Base frame's own modes ([data-hc-theme]).
        "data-hc-theme=dark", "data-hc-theme=\"dark\"", "data-hc-theme=pureDark", "data-hc-theme=\"pureDark\"",
        "NightMode", "nite-mode", "NavyMode", "zsGreenTheme", "zsYellowTheme", "zsRedTheme", "zcliq", ".zd-contrast",
    ];
    let sel = &sel.replace(":not(.zd-contrast)", "");
    if ALT.iter().any(|a| sel.contains(a)) {
        return true;
    }
    // Other Zoho colour themes (green, red, crmPink ...): only take blue.
    if let Some(i) = sel.find("data-desk-theme=") {
        let rest = sel[i + 16..].trim_start_matches('"');
        return !rest.starts_with("blue");
    }
    false
}

/// Zoho Desk's own dark modes (values usable as a fallback).
fn is_desk_dark(sel: &str) -> bool {
    let dark_mode = ["data-desk-mode=dark", "data-desk-mode=\"dark\"", "data-desk-mode=pureDark", "data-desk-mode=\"pureDark\"", "data-hc-theme=dark", "data-hc-theme=\"dark\"", "data-hc-theme=pureDark", "data-hc-theme=\"pureDark\""]
        .iter()
        .any(|a| sel.contains(a));
    let blue_or_any = !sel.contains("data-desk-theme=") || sel.contains("data-desk-theme=blue") || sel.contains("data-desk-theme=\"blue\"");
    dark_mode && blue_or_any && !sel.replace(":not(.zd-contrast)", "").contains(".zd-contrast")
}

/// The element a declaration lands on: the last compound of the selector,
/// with Zoho's mode/theme attribute values generalised so it works in every
/// Zoho mode and theme the agent may have picked.
fn scope_of(selector_part: &str) -> String {
    let last = selector_part.trim().rsplit([' ', '>']).next().unwrap_or("").trim();
    let mut s = last.to_string();
    for attr in ["data-desk-mode", "data-desk-theme"] {
        while let Some(i) = s.find(&format!("[{attr}=")) {
            let end = s[i..].find(']').map(|e| i + e + 1).unwrap_or(s.len());
            s.replace_range(i..end, &format!("[{attr}\u{1}]"));
        }
    }
    s = s.replace('\u{1}', "").replace(":not(.zd-contrast)", "");
    while s.contains("[data-desk-mode][data-desk-mode]") {
        s = s.replace("[data-desk-mode][data-desk-mode]", "[data-desk-mode]");
    }
    s
}

pub fn build(css_dir: &Path, cfg: &MapCfg) -> Result<Output, String> {
    let mut files: Vec<_> = std::fs::read_dir(css_dir)
        .map_err(|e| format!("{}: {e} (run with --fetch-zoho first)", css_dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "css" || x == "js"))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(format!("{} has no .css files (run with --fetch-zoho)", css_dir.display()));
    }

    let mut decls: BTreeMap<String, Vec<Decl>> = BTreeMap::new();
    let mut referenced: HashSet<String> = HashSet::new();
    let mut roles: BTreeMap<String, String> = BTreeMap::new();
    let mut literals: Vec<Literal> = Vec::new();
    let mut sites: Vec<Site> = Vec::new();
    // How each variable is used: var name -> property kinds that read it.
    let mut usage: HashMap<String, BTreeSet<&'static str>> = HashMap::new();
    for f in &files {
        let raw = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        // Scripts: only the CSS they embed counts, and it uses hard-coded
        // colours, so its colour declarations are re-themed rule by rule.
        let is_js = f.extension().is_some_and(|x| x == "js");
        let text = if is_js { embedded_css(&raw) } else { raw };
        collect_refs(&text, &mut referenced);
        parse_rules(&text, false, &mut |s, _l, body| {
            collect_usage(body, &mut usage);
            if !is_alt_mode(s) {
                collect_sites(s, body, &mut sites);
            }
        });
        if is_js {
            parse_rules(&text, false, &mut |selector, _layered, body| collect_literals(selector, body, &mut literals));
        }
        // Some Zoho modules only ship their dark-mode file when the agent uses
        // dark mode; those values are kept but flagged.
        let fname = f.file_name().unwrap_or_default().to_string_lossy().to_string();
        let file_dark = fname.contains("Dark") || fname.contains("Night");
        parse_rules(&text, false, &mut |selector, layered, body| {
            let dark = if is_alt_mode(selector) {
                // Zoho's own dark modes count; other products' modes don't.
                if !is_desk_dark(selector) {
                    return;
                }
                true
            } else {
                // Other Zoho products' own dark modes ([data-gcchat-mode=dark] ...).
                file_dark || selector.contains("mode=dark") || selector.contains("mode=\"dark\"")
            };
            for (name, value) in custom_props(body) {
                decls.entry(name).or_default().push(Decl { selector: selector.to_string(), value, layered, dark });
            }
        });
    }

    // Environment for resolving var(): first light-mode declaration wins,
    // preferring the plain/"light-light" variants over the dark-header ones.
    // Light values win; dark ones fill in for variables that only exist there.
    let best_of = |list: &[Decl]| -> usize {
        (0..list.len()).min_by_key(|&i| (list[i].dark, darkish_scope(&list[i].selector))).unwrap()
    };
    let mut env: HashMap<String, String> = HashMap::new();
    let mut dark_env: HashMap<String, String> = HashMap::new();
    for (name, list) in &decls {
        let best = &list[best_of(list)];
        env.insert(name.clone(), best.value.clone());
        if let Some(d) = list.iter().find(|d| d.dark) {
            dark_env.insert(name.clone(), d.value.clone());
        }
    }
    for (k, v) in &env {
        dark_env.entry(k.clone()).or_insert_with(|| v.clone());
    }
    // Zoho's greyscale option sets this to 0; classify the normal colours.
    env.insert("--zd-saturation".into(), "1".into());
    dark_env.insert("--zd-saturation".into(), "1".into());

    let mut by_role: BTreeMap<String, usize> = BTreeMap::new();
    // scope set (sorted) -> (layered?, declarations)
    let mut groups: BTreeMap<(Vec<String>, bool), Vec<(String, String)>> = BTreeMap::new();
    let mut candidates = 0;
    let mut split_vars = 0;
    let mut unresolved = 0;
    let mut warnings = Vec::new();
    for (role, _) in cfg.force.iter().map(|(n, r)| (r, n)).chain(cfg.contains.iter().map(|(p, r)| (r, p))) {
        if role != "keep" && !ROLES.contains(&role.as_str()) {
            warnings.push(format!("zoho-map.toml: unknown role \"{role}\" (roles: {})", ROLES.join(", ")));
        }
    }

    for (name, list) in &decls {
        // Only variables something actually reads; the rest are dead weight.
        // A pinned variable is kept even if the snapshot has no rule reading
        // it (it may be read from a stylesheet Zoho loads on demand).
        if !referenced.contains(name) && !cfg.force.contains_key(name) {
            continue;
        }
        let best = &list[best_of(list)];
        let Some(colour) = resolve_colour(&best.value, if best.dark { &dark_env } else { &env }) else {
            if looks_like_colour(&best.value) {
                unresolved += 1;
                if std::env::var_os("MD_DEBUG").is_some() && unresolved <= 15 {
                    eprintln!("unresolved {name}: {} => {:?}", best.value, substitute_vars(&best.value, &env, 0));
                }
            }
            continue;
        };
        candidates += 1;
        let role = cfg
            .force
            .get(name)
            .cloned()
            .or_else(|| cfg.contains.iter().find(|(p, _)| name.contains(p.as_str())).map(|(_, r)| r.clone()))
            .or_else(|| classify(name, colour, best.dark).map(str::to_string))
            .or_else(|| {
                // Palette variables (--zd_smoke64, --dot_white ...) say nothing
                // about their role, but if every rule that reads one uses it the
                // same way (only as a background, say) that settles it.
                let kinds = usage.get(name)?;
                (kinds.len() == 1).then_some(())?;
                let kind = kinds.iter().next()?;
                classify(&format!("{name}_used_{kind}"), colour, best.dark).map(str::to_string)
            });
        let Some(role) = role else { continue };
        if role == "keep" || !ROLES.contains(&role.as_str()) {
            continue;
        }
        roles.insert(name.clone(), role);
    }

    // Pass 2: a variable that only ever points at another mapped variable
    // (`--listHeader_border_color: var(--zd-border-primary)`) follows it on
    // its own, so it needs no rule. Keeps the CSS small and the intent intact.
    let pure_ref = |v: &str| -> Option<String> {
        let v = v.trim();
        let inner = v.strip_prefix("var(")?.strip_suffix(')')?;
        let name = inner.trim();
        (!name.contains([',', '(', ' '])).then(|| name.to_string())
    };
    // Roles are decided per declaration, not per variable: component variables
    // such as --button_bg_color are primary in one rule and transparent in
    // another, and each rule keeps its own meaning. A declaration that just
    // points at a themed variable follows it and needs nothing.
    for name in roles.keys() {
        let mut per_decl: Vec<(BTreeSet<String>, bool, String)> = Vec::new();
        // Light declarations decide; dark ones only where no light one exists.
        let has_light = decls[name].iter().any(|d| !d.dark);
        let mut dark_scopes: BTreeSet<String> = BTreeSet::new();
        let mut dark_layered = true;
        let mut dark_literal = false;
        for d in &decls[name] {
            if has_light && d.dark {
                dark_scopes.extend(split_top(&d.selector, ',').into_iter().map(scope_of));
                dark_literal |= pure_ref(&d.value).is_none();
                dark_layered &= d.layered;
                continue;
            }
            if pure_ref(&d.value).is_some_and(|t| roles.contains_key(&t)) {
                continue;
            }
            let Some(colour) = resolve_colour(&d.value, if d.dark { &dark_env } else { &env }) else { continue };
            let role = cfg
                .force
                .get(name)
                .cloned()
                .or_else(|| cfg.contains.iter().find(|(p, _)| name.contains(p.as_str())).map(|(_, r)| r.clone()))
                .or_else(|| classify(name, colour, d.dark).map(str::to_string))
                .or_else(|| {
                    let kinds = usage.get(name)?;
                    (kinds.len() == 1).then_some(())?;
                    classify(&format!("{name}_used_{}", kinds.iter().next()?), colour, d.dark).map(str::to_string)
                });
            let Some(role) = role.filter(|r| r != "keep" && ROLES.contains(&r.as_str())) else { continue };
            let scopes: BTreeSet<String> = split_top(&d.selector, ',').into_iter().map(scope_of).collect();
            per_decl.push((scopes, d.layered, role));
        }
        if per_decl.is_empty() {
            // Light mode just points at a themed variable, but Zoho's dark mode
            // gives it a literal colour: override that in the dark scopes.
            if dark_literal {
                if let Some(role) = roles.get(name) {
                    let entry = groups.entry((dark_scopes.into_iter().collect(), dark_layered)).or_default();
                    if !entry.iter().any(|(n, _)| n == name) {
                        *by_role.entry(role.clone()).or_default() += 1;
                        entry.push((name.clone(), role.clone()));
                    }
                }
            }
            continue;
        }
        // Usual case: every declaration (light, dark, header variants) agrees,
        // so one entry covers the union of their scopes.
        let first_role = per_decl[0].2.clone();
        let mut entries: Vec<(Vec<String>, bool, String)> = Vec::new();
        if per_decl.iter().all(|(_, _, r)| *r == first_role) {
            let mut scopes: BTreeSet<String> = per_decl.iter().flat_map(|(s, _, _)| s.iter().cloned()).collect();
            scopes.extend(dark_scopes.iter().cloned());
            let layered = per_decl.iter().all(|(_, l, _)| *l) && dark_layered;
            entries.push((scopes.into_iter().collect(), layered, first_role));
        } else if decls[name].iter().any(|d| d.selector.contains("data-desk-") || d.selector.contains(":root")) {
            // Theme-level variable whose header/sidebar variants classify
            // differently (dark bar vs light bar): one Motion role for all, the
            // one from its primary light declaration.
            let Some(role) = roles.get(name).cloned() else { continue };
            let mut scopes: BTreeSet<String> = per_decl.iter().flat_map(|(s, _, _)| s.iter().cloned()).collect();
            scopes.extend(dark_scopes.iter().cloned());
            let layered = per_decl.iter().all(|(_, l, _)| *l) && dark_layered;
            entries.push((scopes.into_iter().collect(), layered, role));
        } else {
            // Per-variant component variable (avatar colours, alert borders,
            // button variants): its declarations disagree, so leave all of
            // them to Zoho. Variants that point at themed variables are
            // themed through those; mapping each one here would multiply the
            // stylesheet for little gain.
            split_vars += 1;
            continue;
        }
        for (scopes, layered, role) in entries {
            let entry = groups.entry((scopes, layered)).or_default();
            if !entry.iter().any(|(n, _)| n == name) {
                *by_role.entry(role.clone()).or_default() += 1;
                entry.push((name.clone(), role));
            }
        }
    }

    // All variable rules sit in one nested block under the theme attribute.
    // Nesting keeps each rule's rightmost compound a plain class/attribute
    // (`.zd-lhs-light-dark`), so Chrome files it in its class buckets instead
    // of testing it against every element, and costs the prefix only once.
    let mut css = String::from(":where([data-motion-theme]){");
    let mut mapped = 0;
    for ((scopes, layered), vars) in &groups {
        mapped += vars.len();
        // Unlayered Zoho declarations can't be beaten by layer order; :not(#\9)
        // adds id-level specificity (matches every element) so ours still win.
        let boost = if *layered { "" } else { ":not(#\\9)" };
        let sels: Vec<String> = scopes
            .iter()
            .filter(|s| chrome_ok(s))
            .map(|s| if s == ":root" || s == "html" { format!("&{boost}") } else { format!("{s}{boost}") })
            .collect();
        css.push_str(&sels.join(","));
        css.push('{');
        for (i, (name, role)) in vars.iter().enumerate() {
            if i > 0 {
                css.push(';');
            }
            css.push_str(&format!("{name}:var(--md-{role})"));
        }
        css.push('}');
    }
    css.push('}');
    // Rules that paint straight from an ambiguous palette variable
    // (`.x{background:var(--zd_smoke1)}`) get a per-rule override; the
    // variable itself stays as Zoho set it for its other uses.
    for site in &sites {
        if roles.contains_key(&site.var) {
            continue; // already themed through the variable
        }
        // Only genuine palette entries (literal colour values). Component
        // variables like --button_text_color route through mapped variables
        // and differ per variant; overriding their use sites would flatten them.
        let Some(list) = decls.get(&site.var) else { continue };
        if list.iter().any(|d| d.value.contains("var(")) {
            continue;
        }
        let Some(colour) = env.get(&site.var).and_then(|v| resolve_colour(v, &env)).or_else(|| dark_env.get(&site.var).and_then(|v| resolve_colour(v, &dark_env))) else {
            continue;
        };
        literals.push(Literal {
            selector: site.selector.clone(),
            property: site.property.clone(),
            colour,
            important: site.important,
            fallback: Some(format!("var({})", site.var)),
        });
    }
    let mut literal_rules = 0;
    for lit in &literals {
        let Some(role) = classify(&lit.synthetic_name(), lit.colour, false) else { continue };
        let important = if lit.important { "!important" } else { "" };
        // Same selector + id-level boost, inserted before any pseudo-element.
        let sel: Vec<String> = split_top(&lit.selector, ',')
            .into_iter()
            .filter(|p| chrome_ok(p))
            .map(|part| {
                let part = part.trim();
                match part.find("::") {
                    Some(i) => format!("{}:not(#\\9){}", &part[..i], &part[i..]),
                    None => format!("{part}:not(#\\9)"),
                }
            })
            .collect();
        // No [data-motion-theme] ancestor here: these rules must also reach SVG
        // <use> clones (editor icons), whose shadow trees have no <html>
        // ancestor. --md-* still inherit into them, and when MotionDesk is off
        // they're undefined, so the fallback restores Zoho's exact colour.
        let [r, g, b, a] = lit.colour;
        let orig = lit.fallback.clone().unwrap_or_else(|| crate::color::C { r, g, b, a }.css());
        css.push_str(&format!("{}{{{}:var(--md-{role},{orig}){important}}}", sel.join(","), lit.property));
        literal_rules += 1;
        *by_role.entry(role.to_string()).or_default() += 1;
    }
    mapped += literal_rules;
    Ok(Output { css, mapped, candidates, by_role, unresolved, split: split_vars, warnings })
}

/// Records which kind of property (bg / text / border) reads each variable,
/// directly or as the fallback chain `var(--a, var(--b))`.
fn collect_usage(body: &str, usage: &mut HashMap<String, BTreeSet<&'static str>>) {
    for decl in split_top(body, ';') {
        let Some((p, v)) = decl.split_once(':') else { continue };
        let p = p.trim().to_ascii_lowercase();
        if !v.contains("var(") {
            continue;
        }
        // A variable pointing at another counts by its own role words, e.g.
        // --zdt_button_text: var(--dot_white) is a "text" use of --dot_white.
        let n = p.replace('-', "_");
        let kind = if p.starts_with("--") {
            if n.contains("_bg") || n.contains("background") {
                "bg"
            } else if n.contains("border") || n.contains("_line") || n.contains("divider") {
                "border"
            } else if n.contains("text") || n.contains("color") || n.contains("icon") || n.contains("fill") {
                "text"
            } else {
                "other"
            }
        } else if p.starts_with("background") {
            "bg"
        } else if p == "color" || p == "fill" || p == "stroke" || p == "caret-color" || p == "-webkit-text-fill-color" {
            "text"
        } else if p.starts_with("border") || p.starts_with("outline") {
            "border"
        } else {
            "other" // box-shadow, gradients ...: ambiguous on purpose
        };
        let mut rest = v;
        while let Some(i) = rest.find("var(") {
            let after = &rest[i + 4..];
            let name: String = after.trim_start().chars().take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '_').collect();
            if name.starts_with("--") {
                usage.entry(name).or_default().insert(kind);
            }
            rest = after;
        }
    }
}

/// A hard-coded colour declaration in embedded component CSS.
struct Literal {
    selector: String,
    /// The longhand we override: color, background-color, border-color, fill ...
    property: String,
    colour: [f32; 4],
    important: bool,
    /// What to fall back to when MotionDesk is off (default: the colour).
    fallback: Option<String>,
}

/// A component rule that paints directly from a palette variable.
struct Site {
    selector: String,
    property: String,
    var: String,
    important: bool,
}

/// `prop: var(--x)` (optionally with a fallback) on a colour property.
fn collect_sites(selector: &str, body: &str, out: &mut Vec<Site>) {
    if selector.contains("::-webkit-scrollbar") || selector.contains("::selection") || selector.starts_with(":root") {
        return;
    }
    for decl in split_top(body, ';') {
        let Some((p, v)) = decl.split_once(':') else { continue };
        let p = p.trim().to_ascii_lowercase();
        let important = v.contains("!important");
        let v = v.replace("!important", "");
        let v = v.trim();
        let property = match p.as_str() {
            "color" | "fill" | "background-color" | "border-color" => p.clone(),
            "background" => "background-color".into(),
            "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" => p.clone(),
            _ => continue,
        };
        let Some(inner) = v.strip_prefix("var(").and_then(|s| s.strip_suffix(')')) else { continue };
        let name = split_top(inner, ',')[0].trim();
        if name.starts_with("--") && !name.contains(' ') {
            out.push(Site { selector: selector.trim().to_string(), property, var: name.to_string(), important });
        }
    }
}

impl Literal {
    /// A fake variable name built from the selector and property, so the same
    /// classifier (hover/selected/popup words + colour) decides the role.
    fn synthetic_name(&self) -> String {
        let kind = match self.property.as_str() {
            "color" | "fill" => "text",
            "background-color" => "bg",
            _ => "border",
        };
        let mut words: String = self.selector.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
        // The property already says text/bg/border; selector words like
        // "lineHeight" or "txtbgclr" must not override it. Keep the state and
        // container words (hover, selected, popup, dropdown, editor ...).
        for w in ["outline", "underline", "line", "border", "separator", "divider", "stroke", "text", "txt", "color", "clr", "icon", "font",
                  "fill", "svg", "link", "title", "heading", "label", "placeholder", "count", "background", "bg"] {
            words = words.replace(w, "_");
        }
        format!("--lit_{words}_{kind}")
    }
}

fn collect_literals(selector: &str, body: &str, out: &mut Vec<Literal>) {
    if selector.contains("::-webkit-scrollbar") || selector.contains("::selection") {
        return; // handled by the generic scrollbar/selection rules
    }
    for decl in split_top(body, ';') {
        let Some((p, v)) = decl.split_once(':') else { continue };
        let p = p.trim().to_ascii_lowercase();
        let important = v.contains("!important");
        let v = v.replace("!important", "");
        let property = match p.as_str() {
            "color" | "fill" | "background-color" | "border-color" | "outline-color" => p.clone(),
            "background" => "background-color".into(),
            "border" => "border-color".into(),
            "border-top" | "border-right" | "border-bottom" | "border-left" => format!("{p}-color"),
            "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" => p.clone(),
            _ => continue,
        };
        if v.contains("var(") || v.contains("gradient") || v.contains("url(") {
            continue;
        }
        // First token that parses as a colour (shorthands mix widths/styles in).
        let colour = split_top(v.trim(), ' ').into_iter().find_map(|t| parse_colour(t.trim()));
        if let Some(colour) = colour {
            out.push(Literal { selector: selector.trim().to_string(), property, colour, important, fallback: None });
        }
    }
}

/// CSS strings that webpack's css-loader embeds in a script:
/// `t.push([e.id,'<css>',""])`. Returns them unescaped and concatenated.
fn embedded_css(js: &str) -> String {
    let mut out = String::new();
    for marker in ["push([e.id,'", "push([e.id,\""] {
        let mut rest = js;
        while let Some(i) = rest.find(marker) {
            let mut quote = marker.chars().last().unwrap();
            let mut s = &rest[i + marker.len()..];
            let mut lit = String::new();
            loop {
                let mut chars = s.char_indices();
                let mut end = s.len();
                while let Some((j, c)) = chars.next() {
                    match c {
                        '\\' => match chars.next() {
                            Some((_, 'n')) => lit.push('\n'),
                            Some((_, 't')) => lit.push('\t'),
                            Some((_, other)) => lit.push(other),
                            None => break,
                        },
                        c if c == quote => {
                            end = j;
                            break;
                        }
                        c => lit.push(c),
                    }
                }
                s = &s[(end + 1).min(s.len())..];
                // css-loader joins url() imports in: '...url('+o(n(55))+')...'.
                // Skip the JS expression and carry on with the next piece.
                // The next piece may use the other quote style.
                if s.trim_start().starts_with('+') {
                    match s.find(['\'', '"']) {
                        Some(q) => {
                            quote = s[q..].chars().next().unwrap();
                            lit.push('x'); // placeholder for the url
                            s = &s[q + 1..];
                            continue;
                        }
                        None => break,
                    }
                }
                break;
            }
            out.push_str(&lit);
            out.push('\n');
            rest = s;
        }
    }
    out
}

fn darkish_scope(sel: &str) -> bool {
    sel.contains("light-dark") || sel.contains("darkheading")
}

fn looks_like_colour(v: &str) -> bool {
    let v = v.trim_start();
    v.starts_with('#') || v.starts_with("rgb") || v.starts_with("hsl")
}

/// Decides what a Zoho colour variable is for. `None` = leave Zoho's colour.
pub fn classify(name: &str, c: [f32; 4], dark: bool) -> Option<&'static str> {
    // Zoho mixes --zdt_list_bg and --zd-bg-primary styles; match both alike.
    let n = format!("{}_", name.to_ascii_lowercase().replace('-', "_").trim_start_matches('_'));
    let [r, g, b, a] = c;
    if a < 0.04 || n.contains("shadow") || n.contains("gradient") {
        return None;
    }
    let (h, l, chroma) = hsl(r, g, b);
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    let is_bg_name = has(&["_bg", "bg_", "background", "bgcolor"]) || n.ends_with("bg");
    // "border_color" is a border, "_text" a text colour: border words win.
    // An icon's "border" is its outline stroke (two-tone icons): an icon colour,
    // not a divider line, so it gets a text role.
    let is_border = !is_bg_name && !has(&["icon"]) && has(&["border", "_line", "line_", "separator", "divider", "outline", "stroke"]) && !has(&["underline_text"]);
    let is_text = !is_bg_name && !is_border && has(&["text", "color", "icon", "font", "_fill", "svg", "_fg", "link", "title", "heading", "label", "placeholder", "_count"]);
    let hover = n.contains("hover");
    let active = has(&["active", "selected", "pressed", "focus", "current", "checked"]);
    // Pure palette entries (--dot_white, --zd_snow ...) are used for text *and*
    // backgrounds; only the role-named variables that point at them are mapped.
    if !is_bg_name && !is_text && !is_border && !hover && !active && !n.contains("tooltip") {
        return None;
    }

    // Translucent neutrals are overlays/scrims: keep.
    if a < 0.9 && chroma < 0.08 {
        return None;
    }
    // Selected/current items (nav entries, list rows, tabs) use the soft Motion
    // selection highlight, whatever strength of blue Zoho picked.
    let selected = has(&["selected", "current"]) && !has(&["button", "btn", "cta", "checkbox", "radio", "switch", "toggle"]);
    if selected && chroma >= 0.12 && (195.0..=235.0).contains(&h) || selected && chroma < 0.12 && !is_border {
        if is_text {
            return Some(if l > 0.35 && l < 0.65 && chroma < 0.12 { "sel-text-muted" } else { "sel-text" });
        }
        if !is_border {
            return Some(if hover { "sel-hover" } else { "sel" });
        }
    }
    if dark {
        return classify_dark(&n, h, l, chroma, a, is_text, is_border, hover, active);
    }
    if has(&["tooltip"]) {
        return Some(if is_text { "tooltip-text" } else if is_border { "border" } else { "tooltip" });
    }
    // Zoho's default top bar and dark sidebar are dark with light text. In
    // Motion they're ordinary surfaces, so their light text is ordinary text.
    let on_dark = has(&["topbar", "header", "lhs", "_dark", "dark_", "navbar"]);
    if chroma < 0.12 && on_dark {
        // Only light values are "text on a dark bar"; dark ones fall through.
        if is_text && l > 0.55 {
            return Some(if l > 0.8 { "text" } else { "text-muted" });
        }
        if !is_text && !is_border && l < 0.4 {
            return Some(if hover || active { "surface-hover" } else { "surface" });
        }
    }
    if chroma < 0.12 {
        if is_text {
            return Some(if l > 0.93 { "on-accent" } else if l < 0.3 { "text" } else if l < 0.5 { "text-muted" } else { "text-faint" });
        }
        if is_border {
            return Some(if l > 0.8 { "border" } else { "border-strong" });
        }
        if l < 0.4 {
            return Some("surface"); // dark header/sidebar variants
        }
        if l >= 0.985 {
            if has(&["input", "textbox", "textarea", "field", "search", "editor", "select"]) {
                return Some("input");
            }
            return Some(if has(&["dropbox", "dropdown", "popup", "popover", "modal", "menu", "card", "dialog", "drawer", "panel", "overlay", "notification", "toast"]) { "elevated" } else { "bg" });
        }
        if l >= 0.955 {
            return Some(if active { "sel" } else if hover { "hover" } else { "surface" });
        }
        if l >= 0.9 {
            return Some(if active || hover { "pressed" } else { "surface-hover" });
        }
        return Some(if hover { "scroll-hover" } else { "scroll" });
    }
    let blue = (195.0..=235.0).contains(&h);
    let red = h >= 345.0 || h <= 12.0;
    let green = (90.0..=165.0).contains(&h);
    if blue {
        if is_text {
            return Some(if l > 0.85 { "on-accent" } else { "accent" });
        }
        if is_border {
            return Some(if l > 0.7 { "accent-ring" } else { "accent" });
        }
        if l > 0.85 || a < 0.5 {
            return Some(if active { "sel" } else if hover { "sel-hover" } else { "accent-soft" });
        }
        return Some(if active && hover { "accent-pressed" } else if hover || active { "accent-hover" } else { "accent" });
    }
    if red {
        return Some(if is_text || is_border || l <= 0.85 { "danger" } else { "danger-soft" });
    }
    if green {
        return Some(if is_text || is_border || l <= 0.85 { "success" } else { "success-soft" });
    }
    None
}

/// Same roles, read from a dark-mode value (only used for variables that Zoho
/// declares in dark mode alone). Lightness scales run the other way.
#[allow(clippy::too_many_arguments)]
fn classify_dark(n: &str, h: f32, l: f32, chroma: f32, a: f32, is_text: bool, is_border: bool, hover: bool, active: bool) -> Option<&'static str> {
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["tooltip"]) {
        return Some(if is_text { "tooltip-text" } else if is_border { "border" } else { "tooltip" });
    }
    if chroma < 0.12 {
        if is_text {
            return Some(if l > 0.93 && has(&["cta", "button", "btn", "primary_bg", "badge"]) { "on-accent" } else if l > 0.78 { "text" } else if l > 0.55 { "text-muted" } else { "text-faint" });
        }
        if is_border {
            return Some(if l < 0.3 { "border" } else { "border-strong" });
        }
        if l > 0.6 {
            return None; // light patches in dark mode (rare): leave them
        }
        if l < 0.15 {
            if has(&["input", "textbox", "textarea", "field", "search", "editor", "select"]) {
                return Some("input");
            }
            return Some(if has(&["dropbox", "dropdown", "popup", "popover", "modal", "menu", "card", "dialog", "drawer", "panel", "overlay", "notification", "toast"]) { "elevated" } else { "bg" });
        }
        if l < 0.2 {
            return Some(if active { "sel" } else if hover { "hover" } else { "surface" });
        }
        if l < 0.27 {
            return Some(if active || hover { "pressed" } else { "surface-hover" });
        }
        return Some(if hover { "scroll-hover" } else { "scroll" });
    }
    let soft = l < 0.3 || a < 0.5;
    if (195.0..=235.0).contains(&h) {
        if is_text {
            return Some("accent");
        }
        if is_border {
            return Some(if soft { "accent-ring" } else { "accent" });
        }
        if soft {
            return Some(if active { "sel" } else if hover { "sel-hover" } else { "accent-soft" });
        }
        return Some(if hover || active { "accent-hover" } else { "accent" });
    }
    if h >= 345.0 || h <= 12.0 {
        return Some(if !is_text && !is_border && soft { "danger-soft" } else { "danger" });
    }
    if (90.0..=165.0).contains(&h) {
        return Some(if !is_text && !is_border && soft { "success-soft" } else { "success" });
    }
    None
}

fn hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let l = (mx + mn) / 2.0;
    let ch = mx - mn;
    let mut h = 0.0;
    if ch > 0.0 {
        h = if mx == r { ((g - b) / ch).rem_euclid(6.0) } else if mx == g { (b - r) / ch + 2.0 } else { (r - g) / ch + 4.0 };
        h = (h * 60.0).rem_euclid(360.0);
    }
    (h, l, ch)
}

// ---------------------------------------------------------------- parsing

/// Walks a stylesheet. Calls `f(selector, layered, declarations_body)` for
/// every style rule, descending into @layer/@media/@supports blocks.
fn parse_rules(src: &str, layered: bool, f: &mut dyn FnMut(&str, bool, &str)) {
    let b = src.as_bytes();
    let mut i = 0;
    let mut start = 0;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = src[i + 2..].find("*/").map(|j| i + 2 + j + 2).unwrap_or(b.len());
                start = i;
                continue;
            }
            b'"' | b'\'' => {
                i = skip_string(b, i);
                continue;
            }
            b';' => {
                // Statement at-rule such as `@layer a, b;` or `@import`.
                start = i + 1;
            }
            b'{' => {
                let prelude = src[start..i].trim();
                let end = matching_brace(b, i);
                let body = &src[i + 1..end.saturating_sub(1).max(i + 1)];
                if let Some(at) = prelude.strip_prefix('@') {
                    let kw = at.split(|c: char| c.is_whitespace() || c == '(').next().unwrap_or("");
                    match kw {
                        "layer" => parse_rules(body, true, f),
                        "media" | "supports" | "container" | "document" => parse_rules(body, layered, f),
                        _ => {} // keyframes, font-face, page ...
                    }
                } else if !prelude.is_empty() {
                    f(prelude, layered, body);
                }
                i = end;
                start = i;
                continue;
            }
            b'}' => start = i + 1,
            _ => {}
        }
        i += 1;
    }
}

fn skip_string(b: &[u8], i: usize) -> usize {
    let q = b[i];
    let mut j = i + 1;
    while j < b.len() && b[j] != q {
        if b[j] == b'\\' {
            j += 1;
        }
        j += 1;
    }
    j + 1
}

/// Index just past the `}` matching the `{` at `open`.
fn matching_brace(b: &[u8], open: usize) -> usize {
    let mut depth = 0;
    let mut i = open;
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => {
                i = skip_string(b, i);
                continue;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                    i += 1;
                }
                i += 2;
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    b.len()
}

/// `--name: value` pairs from a declaration block.
fn custom_props(body: &str) -> Vec<(String, String)> {
    split_top(body, ';')
        .into_iter()
        .filter_map(|d| {
            let d = d.trim();
            if !d.starts_with("--") {
                return None;
            }
            let (n, v) = d.split_once(':')?;
            let v = v.trim().trim_end_matches("!important").trim();
            Some((n.trim().to_string(), v.to_string()))
        })
        .collect()
}

/// Splits on `sep` outside brackets and strings.
fn split_top(s: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quote = None;
    let mut start = 0;
    for (i, c) in s.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                '"' | '\'' => quote = Some(c),
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                c if c == sep && depth == 0 => {
                    out.push(&s[start..i]);
                    start = i + c.len_utf8();
                }
                _ => {}
            },
        }
    }
    out.push(&s[start..]);
    out
}

fn collect_refs(src: &str, out: &mut HashSet<String>) {
    let mut rest = src;
    while let Some(i) = rest.find("var(") {
        let after = &rest[i + 4..];
        let name: String = after.trim_start().chars().take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '_').collect();
        if name.starts_with("--") {
            out.insert(name);
        }
        rest = after;
    }
}

// ---------------------------------------------------------------- values

/// Resolves a Zoho value (var(), calc(), hsla() ...) to straight RGBA 0..1.
pub fn resolve_colour(value: &str, env: &HashMap<String, String>) -> Option<[f32; 4]> {
    let v = substitute_vars(value, env, 0)?;
    parse_colour(v.trim())
}

fn substitute_vars(value: &str, env: &HashMap<String, String>, depth: u8) -> Option<String> {
    if depth > 12 {
        return None;
    }
    let mut out = String::new();
    let mut rest = value;
    while let Some(i) = rest.find("var(") {
        out.push_str(&rest[..i]);
        let inner_start = i + 4;
        let close = find_close(rest, inner_start)?;
        let inner = &rest[inner_start..close];
        let parts = split_top(inner, ',');
        let name = parts[0].trim();
        let fallback = (parts.len() > 1).then(|| inner[parts[0].len() + 1..].trim());
        let resolved = match env.get(name) {
            Some(v) => substitute_vars(v, env, depth + 1),
            None => fallback.and_then(|f| substitute_vars(f, env, depth + 1)),
        }?;
        out.push_str(&resolved);
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// Index of the `)` closing a group whose content starts at `from`.
fn find_close(s: &str, from: usize) -> Option<usize> {
    let mut depth = 1;
    for (i, c) in s[from..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(from + i);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_colour(v: &str) -> Option<[f32; 4]> {
    let lower = v.to_ascii_lowercase();
    match lower.as_str() {
        "white" => return Some([1.0, 1.0, 1.0, 1.0]),
        "black" => return Some([0.0, 0.0, 0.0, 1.0]),
        "transparent" => return Some([0.0, 0.0, 0.0, 0.0]),
        _ => {}
    }
    if let Some(hex) = lower.strip_prefix('#') {
        let d: Vec<u8> = hex.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
        let (r, g, b, a) = match d.len() {
            3 => (d[0] * 17, d[1] * 17, d[2] * 17, 255),
            4 => (d[0] * 17, d[1] * 17, d[2] * 17, d[3] * 17),
            6 => (d[0] * 16 + d[1], d[2] * 16 + d[3], d[4] * 16 + d[5], 255),
            8 => (d[0] * 16 + d[1], d[2] * 16 + d[3], d[4] * 16 + d[5], d[6] * 16 + d[7]),
            _ => return None,
        };
        return Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a as f32 / 255.0]);
    }
    let open = lower.find('(')?;
    let func = &lower[..open];
    let close = find_close(&lower, open + 1)?;
    let args_s = &lower[open + 1..close];
    let mut args: Vec<&str> = split_top(args_s, ',');
    if args.len() == 1 {
        args = args_s.split(['/', ' ']).filter(|s| !s.trim().is_empty()).collect();
    }
    let nums: Vec<(f32, bool)> = args.iter().map(|a| eval(a.trim())).collect::<Option<_>>()?;
    let alpha = |i: usize| nums.get(i).map(|&(x, pct)| if pct && x > 1.0 { x / 100.0 } else { x }).unwrap_or(1.0).clamp(0.0, 1.0);
    match func {
        "rgb" | "rgba" if nums.len() >= 3 => {
            let ch = |i: usize| {
                let (x, pct) = nums[i];
                (if pct { x / 100.0 } else { x / 255.0 }).clamp(0.0, 1.0)
            };
            Some([ch(0), ch(1), ch(2), alpha(3)])
        }
        "hsl" | "hsla" if nums.len() >= 3 => {
            let h = nums[0].0.rem_euclid(360.0) / 360.0;
            let s = (nums[1].0 / 100.0).clamp(0.0, 1.0);
            let l = (nums[2].0 / 100.0).clamp(0.0, 1.0);
            let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
            let p = 2.0 * l - q;
            let hue = |mut t: f32| {
                t = t.rem_euclid(1.0);
                if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t } else if t < 0.5 { q } else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 } else { p }
            };
            Some([hue(h + 1.0 / 3.0), hue(h), hue(h - 1.0 / 3.0), alpha(3)])
        }
        _ => None,
    }
}

/// Evaluates a number, percentage or calc() expression. Returns (value, is_percent).
fn eval(s: &str) -> Option<(f32, bool)> {
    let toks = tokenize(s)?;
    let mut pos = 0;
    let mut pct = false;
    let v = expr(&toks, &mut pos, &mut pct)?;
    (pos == toks.len()).then_some((v, pct))
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f32),
    Op(char),
}

fn tokenize(s: &str) -> Option<Vec<Tok>> {
    let s = s.replace("calc(", "(");
    let b: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' || (c == '-' && matches!(out.last(), None | Some(Tok::Op(_))) && b.get(i + 1).is_some_and(|n| n.is_ascii_digit() || *n == '.')) {
            let st = i;
            i += 1;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == '.' || b[i] == 'e') {
                i += 1;
            }
            let n: f32 = b[st..i].iter().collect::<String>().parse().ok()?;
            // Units: % (kept as a flag by the caller), deg, or nothing.
            while i < b.len() && (b[i] == '%' || b[i].is_ascii_alphabetic()) {
                if b[i] == '%' {
                    out.push(Tok::Num(n));
                    out.push(Tok::Op('%'));
                    i += 1;
                    break;
                }
                i += 1;
            }
            if out.last() != Some(&Tok::Op('%')) {
                out.push(Tok::Num(n));
            }
        } else if "+-*/()".contains(c) {
            out.push(Tok::Op(c));
            i += 1;
        } else {
            return None;
        }
    }
    Some(out)
}

fn expr(t: &[Tok], p: &mut usize, pct: &mut bool) -> Option<f32> {
    let mut v = term(t, p, pct)?;
    while let Some(Tok::Op(op @ ('+' | '-'))) = t.get(*p) {
        *p += 1;
        let r = term(t, p, pct)?;
        v = if *op == '+' { v + r } else { v - r };
    }
    Some(v)
}

fn term(t: &[Tok], p: &mut usize, pct: &mut bool) -> Option<f32> {
    let mut v = atom(t, p, pct)?;
    while let Some(Tok::Op(op @ ('*' | '/'))) = t.get(*p) {
        *p += 1;
        let r = atom(t, p, pct)?;
        v = if *op == '*' { v * r } else { v / r };
    }
    Some(v)
}

fn atom(t: &[Tok], p: &mut usize, pct: &mut bool) -> Option<f32> {
    match t.get(*p)? {
        Tok::Num(n) => {
            *p += 1;
            if t.get(*p) == Some(&Tok::Op('%')) {
                *p += 1;
                *pct = true;
            }
            Some(*n)
        }
        Tok::Op('(') => {
            *p += 1;
            let v = expr(t, p, pct)?;
            if t.get(*p) != Some(&Tok::Op(')')) {
                return None;
            }
            *p += 1;
            Some(v)
        }
        Tok::Op('-') => {
            *p += 1;
            Some(-atom(t, p, pct)?)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> HashMap<String, String> {
        [("--zd-saturation", "1"), ("--zdc_x", "0%"), ("--dot_white", "#fff")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn resolves_zoho_hsla() {
        let c = resolve_colour("hsla(212,calc(var(--zd-saturation, 1)*91.84%),calc(48.04% + var(--zdc_x)),calc(1 + var(--zdc_x)))", &env()).unwrap();
        // #0a6ee9-ish Zoho blue
        assert!((c[0] - 0.04).abs() < 0.02 && (c[2] - 0.92).abs() < 0.02 && c[3] == 1.0, "{c:?}");
        assert_eq!(resolve_colour("var(--dot_white)", &env()).unwrap(), [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(resolve_colour("hsla(0,calc(var(--zd-saturation, 1)*0%),0.00%,0.12)", &env()).unwrap()[3], 0.12);
        assert!(resolve_colour("12px", &env()).is_none());
    }

    #[test]
    fn walks_layers() {
        let mut seen = Vec::new();
        parse_rules("@layer a,b;@layer a{x{--a:#fff}@media (x){y{--b:1}}}z{--c:red}@keyframes k{0%{--d:1}}", false, &mut |s, l, b| seen.push((s.to_string(), l, b.to_string())));
        assert_eq!(seen, vec![("x".into(), true, "--a:#fff".into()), ("y".into(), true, "--b:1".into()), ("z".into(), false, "--c:red".into())]);
    }

    #[test]
    fn extracts_and_classifies_embedded_css() {
        let js = r#"x},773:(e,t,n)=>{t.push([e.id,'.KB_Editor{\n\tbackground-color: #fff;\n}\n.zde_toolbarListItem:hover{color:#474a54 !important}',""])}"#;
        let css = embedded_css(js);
        assert!(css.contains(".KB_Editor{\n\tbackground-color: #fff;"), "{css}");
        let mut lits = Vec::new();
        parse_rules(&css, false, &mut |s, _, b| collect_literals(s, b, &mut lits));
        assert_eq!(lits.len(), 2);
        assert_eq!(classify(&lits[0].synthetic_name(), lits[0].colour, false), Some("input"));
        assert!(lits[1].important);
        assert_eq!(classify(&lits[1].synthetic_name(), lits[1].colour, false), Some("text-muted"));
    }

    #[test]
    fn scopes_generalise() {
        assert_eq!(scope_of("[data-desk-mode=light][data-desk-theme=blue] .zd-lhs-light-dark"), ".zd-lhs-light-dark");
        assert_eq!(scope_of("[data-desk-mode=light]:not(.zd-contrast)"), "[data-desk-mode]");
        assert_eq!(scope_of("[data-desk-mode=\"light\"][data-desk-theme=\"blue\"]"), "[data-desk-mode][data-desk-theme]");
    }

    #[test]
    fn classifies() {
        assert_eq!(classify("--zdt_common_bg", [1.0, 1.0, 1.0, 1.0], false), Some("bg"));
        assert_eq!(classify("--zdt_listitem_title_text", [0.1, 0.1, 0.12, 1.0], false), Some("text"));
        assert_eq!(classify("--zdt_cta_primary_bg", [0.04, 0.43, 0.92, 1.0], false), Some("accent"));
        assert_eq!(classify("--zdt_x_box_shadow", [0.0, 0.0, 0.0, 0.2], false), None);
    }
}

/// Selector lists in nested/plain rules are unforgiving: one selector Chrome
/// doesn't know (Firefox/IE-only pseudos) would void the whole rule.
fn chrome_ok(sel: &str) -> bool {
    !sel.contains(":-moz-") && !sel.contains("::-moz-") && !sel.contains(":-ms-") && !sel.contains("::-ms-") && !sel.trim().is_empty()
}
