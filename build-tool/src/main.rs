//! motiondesk-build: turns the Motion themes + CSS sources into the
//! unpacked MotionDesk Chrome extension in dist/.
//!
//!   cargo run -p motiondesk-build              build dist/
//!   cargo run -p motiondesk-build -- --zip     build, then MotionDesk-<version>.zip
//!   cargo run -p motiondesk-build -- --watch   rebuild on changes
//!   --strict                                   fail on contrast warnings / bad user themes

mod color;
mod css;
mod icon;
mod tokens;
mod zoho;

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;

#[derive(Deserialize)]
struct Config {
    extension: ExtensionCfg,
    hosts: HostsCfg,
}

#[derive(Deserialize)]
struct ExtensionCfg {
    name: String,
    version: String,
    description: String,
    default_theme: String,
}

#[derive(Deserialize)]
struct HostsCfg {
    /// Zoho Desk hosts, e.g. "desk.zoho.com".
    domains: Vec<String>,
    /// Paths the content script runs on, e.g. "/agent/*".
    paths: Vec<String>,
}

/// motiondesk.local.toml (optional, git-ignored).
#[derive(Deserialize, Default)]
struct LocalCfg {
    #[serde(default)]
    hosts: LocalHosts,
}

#[derive(Deserialize, Default)]
struct LocalHosts {
    #[serde(default)]
    domains: Vec<String>,
}

struct Opts {
    root: PathBuf,
    out: PathBuf,
    zip: bool,
    strict: bool,
    watch: bool,
    fetch: bool,
    /// Adds the auto-reload service worker (never in --zip builds).
    dev: bool,
    /// Dev-only A/B baseline: installed but injects nothing (for perf tests).
    inert: bool,
}

fn main() {
    let mut opts = Opts {
        root: Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf(),
        out: PathBuf::new(),
        zip: false,
        strict: false,
        watch: false,
        fetch: false,
        dev: false,
        inert: false,
    };
    let mut out = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--zip" => opts.zip = true,
            "--strict" => opts.strict = true,
            "--watch" => {
                opts.watch = true;
                opts.dev = true;
            }
            "--dev" => opts.dev = true,
            "--inert" => {
                opts.inert = true;
                opts.dev = true;
            }
            "--fetch-zoho" => opts.fetch = true,
            "--root" => opts.root = args.next().map(PathBuf::from).unwrap_or_else(|| die("--root needs a path")),
            "--out" => out = args.next().map(PathBuf::from),
            "-h" | "--help" => {
                println!("motiondesk-build [--zip] [--watch] [--strict] [--root DIR] [--out DIR]");
                return;
            }
            other => die(&format!("unknown argument {other} (try --help)")),
        }
    }
    opts.out = out.unwrap_or_else(|| opts.root.join("dist"));

    if opts.fetch {
        if let Err(e) = fetch_zoho(&opts.root) {
            die(&e);
        }
    }
    let ok = run_once(&opts);
    if opts.watch {
        watch(&opts);
    } else if !ok {
        std::process::exit(1);
    }
}

/// Downloads every stylesheet listed in zoho/sources.txt into zoho/css/
/// (replacing the old snapshot). Uses the curl that ships with Windows 10+.
fn fetch_zoho(root: &Path) -> Result<(), String> {
    let list = read(&root.join("zoho").join("sources.txt"))?;
    let urls: Vec<&str> = list.lines().map(str::trim).filter(|l| l.starts_with("https://")).collect();
    if urls.is_empty() {
        return Err("zoho/sources.txt lists no https:// URLs".into());
    }
    let dir = root.join("zoho").join("css");
    let tmp = root.join("zoho").join("css.new");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    for url in &urls {
        let name = url.rsplit('/').next().unwrap_or("x.css").split('?').next().unwrap_or("x.css");
        let status = std::process::Command::new("curl")
            .args(["-sS", "--fail", "-o"])
            .arg(tmp.join(name))
            .arg(url)
            .status()
            .map_err(|e| format!("can't run curl: {e}"))?;
        if !status.success() {
            return Err(format!("download failed: {url}"));
        }
        println!("fetched {name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&tmp, &dir).map_err(|e| e.to_string())?;
    Ok(())
}

fn die(msg: &str) -> ! {
    eprintln!("error: {msg}");
    std::process::exit(2);
}

fn run_once(opts: &Opts) -> bool {
    let t0 = Instant::now();
    match build(opts) {
        Ok(report) => {
            println!("{report}");
            println!("built in {} ms -> {}", t0.elapsed().as_millis(), opts.out.display());
            true
        }
        Err(e) => {
            eprintln!("BUILD FAILED\n{e}");
            false
        }
    }
}

fn read(p: &Path) -> Result<String, String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

fn build(opts: &Opts) -> Result<String, String> {
    let root = &opts.root;
    let mut cfg: Config = toml::from_str(&read(&root.join("motiondesk.toml"))?).map_err(|e| format!("motiondesk.toml: {e}"))?;
    // Optional, git-ignored motiondesk.local.toml: extra hosts for your own
    // portals (e.g. a custom domain), kept out of the shared config.
    if let Ok(text) = std::fs::read_to_string(root.join("motiondesk.local.toml")) {
        let local: LocalCfg = toml::from_str(&text).map_err(|e| format!("motiondesk.local.toml: {e}"))?;
        for d in local.hosts.domains {
            let d = d.trim().trim_start_matches("https://").trim_end_matches('/').to_string();
            if !d.is_empty() && !d.contains(['/', '*', ' ']) && !cfg.hosts.domains.contains(&d) {
                cfg.hosts.domains.push(d);
            } else if d.contains(['/', '*', ' ']) {
                return Err(format!("motiondesk.local.toml: \"{d}\" should be a plain host name like support.example.com"));
            }
        }
    }
    let selectors = css::Selectors::load(&root.join("selectors.toml"))?;
    let mut warnings: Vec<String> = Vec::new();

    // ---- Themes -------------------------------------------------------
    let (mut themes, mut problems) = motion_theme::load_themes();
    // MotionDesk's own extra themes (themes/*.toml, the same Motion theme
    // format). Built-in and %APPDATA%Motion	hemes files with the same id win.
    if let Ok(entries) = std::fs::read_dir(root.join("themes")) {
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect();
        paths.sort();
        for p in paths {
            let id = p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
            if themes.iter().any(|t| t.id == id) {
                continue;
            }
            match read(&p).and_then(|text| motion_theme::Theme::parse(&id, &text)) {
                Ok(t) => themes.push(t),
                Err(e) => problems.push(e),
            }
        }
    }
    for p in problems {
        warnings.push(format!("user theme skipped (missing/invalid tokens): {p}"));
    }
    themes.retain(|t| {
        let ok = tokens::valid_id(&t.id);
        if !ok {
            warnings.push(format!("theme file \"{}\" skipped: ids may only use a-z 0-9 - _", t.id));
        }
        ok
    });
    for t in &themes {
        warnings.extend(tokens::contrast_warnings(t));
    }
    if !themes.iter().any(|t| t.id == cfg.extension.default_theme) {
        return Err(format!("default_theme \"{}\" is not a known theme", cfg.extension.default_theme));
    }

    // ---- CSS ----------------------------------------------------------
    let css_dir = root.join("src").join("css");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&css_dir)
        .map_err(|e| format!("{}: {e}", css_dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "css"))
        .collect();
    files.sort();
    let mut used = BTreeSet::new();
    let mut errors = Vec::new();
    let mut base = String::new();
    for f in &files {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        base.push_str(&css::substitute(&name, &read(f)?, &selectors, &mut used, &mut errors));
        base.push('\n');
    }
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    for name in selectors.map.keys().filter(|k| !used.contains(*k)) {
        warnings.push(format!("selectors.toml: {name} is never used"));
    }
    let map_cfg: zoho::MapCfg = match std::fs::read_to_string(root.join("zoho-map.toml")) {
        Ok(t) => toml::from_str(&t).map_err(|e| format!("zoho-map.toml: {e}"))?,
        Err(_) => zoho::MapCfg::default(),
    };
    let zv = zoho::build(&root.join("zoho").join("css"), &map_cfg)?;
    warnings.extend(zv.warnings.iter().cloned());
    let base_min = format!("{}{}", zv.css, css::minify(&base));
    let theme_css: String = themes.iter().map(tokens::theme_block).collect();
    // Build stamp: lets you check which build a tab is running
    // (getComputedStyle(document.documentElement).getPropertyValue('--md-build')).
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
    let stylesheet = format!("{base_min}{theme_css}[data-motion-theme]{{--md-build:{stamp}}}");

    // ---- Content script -----------------------------------------------
    let content = minify_js(&read(&root.join("src").join("content.js"))?)
        .replace("__DEFAULT_THEME__", &cfg.extension.default_theme);

    // ---- Popup data -----------------------------------------------------
    let theme_list: Vec<serde_json::Value> = themes
        .iter()
        .map(|t| serde_json::json!({
            "id": t.id, "name": t.name, "dark": t.is_dark(), "accent": t.colors.accent.to_string(),
            // Surface (opaque) and how the selection relates to the accent, so a
            // custom accent can recolour the selection the same way.
            "surface": tokens::tokens(t).into_iter().find(|(k, _)| *k == "surface").map(|(_, v)| v),
            "colors": &t.colors,
            "style": &t.style,
            "selAlpha": tokens::selection_accent_alpha(t),
        }))
        .collect();
    let popup_data = format!(
        "const MD_THEMES={};const MD_DEFAULT=\"{}\";\n",
        serde_json::to_string(&theme_list).unwrap(),
        cfg.extension.default_theme
    );

    // ---- Manifest -----------------------------------------------------
    let matches: Vec<String> = cfg
        .hosts
        .domains
        .iter()
        .flat_map(|d| cfg.hosts.paths.iter().map(move |p| format!("https://{d}{p}")))
        .collect();
    let host_perms: Vec<String> = cfg.hosts.domains.iter().map(|d| format!("https://{d}/*")).collect();
    let manifest = read(&root.join("src").join("manifest.json"))?
        .replace("\"__MATCHES__\"", &serde_json::to_string(&matches).unwrap())
        .replace("\"__HOST_PERMISSIONS__\"", &serde_json::to_string(&host_perms).unwrap())
        .replace("__NAME__", &cfg.extension.name)
        .replace("__VERSION__", &cfg.extension.version)
        .replace("__DESCRIPTION__", &cfg.extension.description);
    let mut manifest_json: serde_json::Value =
        serde_json::from_str(&manifest).map_err(|e| format!("manifest.json is not valid JSON after filling in: {e}"))?;
    let dev = opts.dev && !opts.zip;
    if dev {
        manifest_json["background"] = serde_json::json!({ "service_worker": "dev-reload.js" });
        manifest_json["name"] = serde_json::json!(format!("{} (dev)", cfg.extension.name));
        // Dev-only test hook (see dev-reload.js): the Zoho pages may message the
        // dev service worker to set/get the stored setting.
        manifest_json["externally_connectable"] = serde_json::json!({ "matches": host_perms });
        // Dev-only: lets perf tests on the page load the stylesheet text.
        manifest_json["web_accessible_resources"] = serde_json::json!([{ "resources": ["motiondesk.css"], "matches": host_perms }]);
        if opts.inert {
            manifest_json["content_scripts"][0]["matches"] = serde_json::json!(["https://desk.zoho.uk/__motiondesk_inert__/*"]);
            manifest_json["content_scripts"][1]["matches"] = serde_json::json!(["https://desk.zoho.uk/__motiondesk_inert__/*"]);
            manifest_json["name"] = serde_json::json!(format!("{} (dev, inert)", cfg.extension.name));
        }
    }
    let manifest = serde_json::to_string_pretty(&manifest_json).unwrap();

    if opts.strict && !warnings.is_empty() {
        return Err(format!("--strict: {} warning(s)\n  {}", warnings.len(), warnings.join("\n  ")));
    }

    // ---- Write dist/ ----------------------------------------------------
    let out = &opts.out;
    let _ = std::fs::remove_dir_all(out);
    let popup_out = out.join("popup");
    std::fs::create_dir_all(&popup_out).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(out.join("icons")).map_err(|e| e.to_string())?;
    let write = |p: PathBuf, bytes: &[u8]| std::fs::write(&p, bytes).map_err(|e| format!("{}: {e}", p.display()));
    write(out.join("motiondesk.css"), stylesheet.as_bytes())?;
    write(out.join("content.js"), content.as_bytes())?;
    write(out.join("scroll.js"), minify_js(&read(&root.join("src").join("scroll.js"))?).as_bytes())?;
    write(out.join("manifest.json"), manifest.as_bytes())?;
    write(popup_out.join("themes.js"), popup_data.as_bytes())?;
    if dev {
        write(out.join("dev-reload.js"), read(&root.join("src").join("dev").join("dev-reload.js"))?.as_bytes())?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
        write(out.join("build-id.txt"), stamp.to_string().as_bytes())?;
    }
    let popup_src = root.join("src").join("popup");
    for e in std::fs::read_dir(&popup_src).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        let name = e.file_name();
        let text = read(&p)?;
        let text = match p.extension().and_then(|x| x.to_str()) {
            Some("css") => css::minify(&text),
            Some("js") => minify_js(&text),
            _ => text,
        };
        write(popup_out.join(name), text.as_bytes())?;
    }
    let def = motion_theme::find(&themes, &cfg.extension.default_theme);
    for size in [16u32, 32, 48, 128] {
        write(out.join("icons").join(format!("icon{size}.png")), &icon::png(size, def))?;
    }

    // ---- Report ---------------------------------------------------------
    let mut r = String::new();
    let gz = |s: &str| gzip_len(s.as_bytes());
    r.push_str(&format!("themes: {} ({})\n", themes.len(), themes.iter().map(|t| t.id.as_str()).collect::<Vec<_>>().join(", ")));
    r.push_str(&format!("content.js      {:>6} B  ({} B gzip)  budget 2048 B {}\n", content.len(), gz(&content), if content.len() <= 2048 { "OK" } else { "OVER" }));
    r.push_str(&format!("motiondesk.css  {:>6} B  ({} B gzip)  base {} B + themes {} B ({} B/theme)\n",
        stylesheet.len(), gz(&stylesheet), base_min.len(), theme_css.len(), theme_css.len() / themes.len().max(1)));
    r.push_str(&format!("selectors used: {}/{}\n", used.len(), selectors.map.len()));
    r.push_str(&format!("zoho vars: {} mapped of {} colour vars ({} B of the css, {} unresolved, {} per-variant left to Zoho)\n  {}\n",
        zv.mapped, zv.candidates, zv.css.len(), zv.unresolved, zv.split,
        zv.by_role.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ")));
    if warnings.is_empty() {
        r.push_str("no warnings");
    } else {
        r.push_str(&format!("{} warning(s):\n  {}", warnings.len(), warnings.join("\n  ")));
    }
    if content.len() > 2048 {
        return Err(format!("{r}\ncontent.js is over the 2 KB budget"));
    }

    if opts.zip {
        let zip_path = root.join(format!("{}-{}.zip", cfg.extension.name, cfg.extension.version));
        make_zip(out, &zip_path)?;
        let len = std::fs::metadata(&zip_path).map(|m| m.len()).unwrap_or(0);
        r.push_str(&format!("\nzip: {} ({len} B)", zip_path.display()));
    }
    Ok(r)
}

/// Tiny JS minifier for our own hand-written files: drops whole-line `//`
/// comments, block comments, indentation and blank lines. Lines are joined
/// with '\n', so automatic semicolon insertion behaves exactly as in the source.
fn minify_js(src: &str) -> String {
    let mut no_block = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(i) = rest.find("/*") {
        no_block.push_str(&rest[..i]);
        match rest[i..].find("*/") {
            Some(j) => rest = &rest[i + j + 2..],
            None => {
                rest = "";
                break;
            }
        }
    }
    no_block.push_str(rest);
    // Join lines. After a line ending in { ; , ( or } nothing is needed (our
    // scripts always end statements with ;), otherwise keep the newline so
    // automatic semicolon insertion behaves exactly as in the source.
    let lines: Vec<&str> = no_block.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")).collect();
    let mut out = String::with_capacity(no_block.len());
    for (i, l) in lines.iter().enumerate() {
        if i > 0 {
            let prev = lines[i - 1];
            if !prev.ends_with(['{', ';', ',', '(', '}']) {
                out.push('\n');
            }
        }
        out.push_str(l);
    }
    out
}

fn gzip_len(bytes: &[u8]) -> usize {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    e.write_all(bytes).unwrap();
    e.finish().unwrap().len()
}

fn make_zip(dir: &Path, zip_path: &Path) -> Result<(), String> {
    let f = std::fs::File::create(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut z = zip::ZipWriter::new(f);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut stack = vec![dir.to_path_buf()];
    let mut files = Vec::new();
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p) } else { files.push(p) }
        }
    }
    files.sort();
    for p in files {
        let name = p.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
        z.start_file(name, options).map_err(|e| e.to_string())?;
        z.write_all(&std::fs::read(&p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    }
    z.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn watch(opts: &Opts) {
    use notify::{RecursiveMode, Watcher};
    let (tx, rx) = std::sync::mpsc::channel();
    let mut w = notify::recommended_watcher(tx).unwrap_or_else(|e| die(&format!("watch: {e}")));
    let root = &opts.root;
    let mut targets = vec![
        (root.join("src"), RecursiveMode::Recursive),
        (root.join("selectors.toml"), RecursiveMode::NonRecursive),
        (root.join("motiondesk.toml"), RecursiveMode::NonRecursive),
        (root.join("motiondesk.local.toml"), RecursiveMode::NonRecursive),
        (root.join("themes"), RecursiveMode::NonRecursive),
        (root.join("..").join("MotionShared").join("motion-theme").join("themes"), RecursiveMode::NonRecursive),
    ];
    let user = motion_theme::themes_dir();
    if user.is_dir() {
        targets.push((user, RecursiveMode::NonRecursive));
    }
    for (p, mode) in &targets {
        if let Err(e) = w.watch(p, *mode) {
            eprintln!("watch: can't watch {}: {e}", p.display());
        }
    }
    println!("watching for changes (Ctrl+C to stop)...");
    while let Ok(ev) = rx.recv() {
        let Ok(ev) = ev else { continue };
        if ev.paths.iter().all(|p| p.starts_with(&opts.out)) || !ev.kind.is_modify() && !ev.kind.is_create() && !ev.kind.is_remove() {
            continue;
        }
        // Editors save in bursts: wait for things to settle, then build once.
        std::thread::sleep(Duration::from_millis(150));
        while rx.try_recv().is_ok() {}
        println!("\n--- change detected, rebuilding");
        run_once(opts);
    }
}
