//! Motion theme -> `--md-*` CSS custom properties, plus contrast checks.

use motion_theme::Theme;

use crate::color::{contrast, pre_inverted, C, BLACK, WHITE};

/// One `[data-motion-theme="id"]{...}` block, already minified.
pub fn theme_block(t: &Theme) -> String {
    let mut out = format!("[data-motion-theme=\"{}\"]{{", t.id);
    for (name, value) in tokens(t) {
        out.push_str("--md-");
        out.push_str(name);
        out.push(':');
        out.push_str(&value);
        out.push(';');
    }
    out.pop(); // last ';'
    out.push('}');
    out
}

/// Every custom property for a theme, in a fixed order.
pub fn tokens(t: &Theme) -> Vec<(&'static str, String)> {
    let k = &t.colors;
    let dark = t.is_dark();
    let bg: C = C::from(k.background).over(if dark { BLACK } else { WHITE });
    let surface: C = C::from(k.surface).over(bg);
    let text: C = C::from(k.text).over(bg);
    let accent: C = C::from(k.accent).over(bg);
    let toward = if dark { WHITE } else { BLACK };

    // Derived shades. Everything solid, so Zoho's own backgrounds are fully covered.
    let hover = text.with_alpha(if dark { 0.06 } else { 0.05 }).over(bg);
    let pressed = text.with_alpha(if dark { 0.10 } else { 0.09 }).over(bg);
    let surface_hover = text.with_alpha(0.06).over(surface);
    let elevated = if dark { surface.mix(WHITE, 0.035) } else { bg.mix(WHITE, 0.85) };
    // Sunken (inputs on light themes sit on white, on dark slightly below surface).
    let input = if dark { bg.mix(surface, 0.55) } else { bg.mix(WHITE, 0.9) };
    // Translucent selections are composited over the *surface*: the left nav
    // and panels sit on surface, and a highlight blended over the page
    // background can end up almost the same colour as the surface.
    let sel = C::from(k.selection).over(surface);
    let sel_hover = text.with_alpha(0.04).over(sel);
    let accent_hover = accent.mix(toward, 0.12);
    let accent_pressed = accent.mix(BLACK, 0.16);
    let shadow_a = t.style.shadow.clamp(0.0, 1.0) * if dark { 0.75 } else { 0.4 };
    let shadow_col = BLACK.with_alpha(shadow_a);
    let shadow_col_sm = BLACK.with_alpha(shadow_a * 0.6);
    let radius = t.style.corner_radius.clamp(0.0, 32.0);
    let glass_a = t.style.glass_opacity.clamp(0.0, 1.0);

    let px = |v: f32| {
        let v = (v * 10.0).round() / 10.0;
        if v == 0.0 { "0".to_string() } else { format!("{v}px") }
    };

    vec![
        ("bg", bg.css()),
        ("surface", surface.css()),
        ("surface-hover", surface_hover.css()),
        ("elevated", elevated.css()),
        ("input", input.css()),
        ("hover", hover.css()),
        ("pressed", pressed.css()),
        ("text", text.css()),
        ("text-muted", C::from(k.text_muted).over(bg).css()),
        ("text-faint", C::from(k.text_faint).over(bg).css()),
        ("accent", accent.css()),
        ("accent-hover", accent_hover.css()),
        ("accent-pressed", accent_pressed.css()),
        ("accent-soft", accent.with_alpha(if dark { 0.22 } else { 0.18 }).css()),
        ("accent-ring", accent.with_alpha(0.45).css()),
        ("on-accent", C::from(k.on_accent).over(accent).css()),
        ("sel", sel.css()),
        ("sel-hover", sel_hover.css()),
        ("sel-text", C::from(k.selection_text).over(sel).css()),
        ("sel-text-muted", C::from(k.selection_text_muted).over(sel).css()),
        ("border", C::from(k.border).over(bg).css()),
        ("border-strong", C::from(k.border).with_alpha((C::from(k.border).a * 2.0).min(1.0)).over(bg).css()),
        ("danger", C::from(k.danger).over(bg).css()),
        ("danger-soft", C::from(k.danger).with_alpha(0.16).css()),
        ("success", C::from(k.success).over(bg).css()),
        ("success-soft", C::from(k.success).with_alpha(0.16).css()),
        ("glass", bg.with_alpha(glass_a).css()),
        // Frosted "glass menus": the raised surface at the theme's glass opacity.
        ("elevated-glass", elevated.with_alpha(glass_a.clamp(0.55, 0.9)).css()),
        ("tooltip", if dark { elevated.mix(WHITE, 0.08).css() } else { text.css() }),
        ("tooltip-text", if dark { text.css() } else { bg.css() }),
        ("scroll", text.with_alpha(if dark { 0.18 } else { 0.22 }).over(bg).css()),
        ("scroll-hover", text.with_alpha(if dark { 0.32 } else { 0.36 }).over(bg).css()),
        ("radius", px(radius)),
        ("radius-sm", px((radius * 0.57).round())),
        ("radius-xs", px((radius * 0.36).round())),
        ("shadow", format!("0 12px 32px {}", shadow_col.css())),
        ("shadow-sm", format!("0 2px 8px {}", shadow_col_sm.css())),
        ("scheme", if dark { "dark".into() } else { "light".into() }),
        // Email bodies: dark themes show them inverted (like Zoho's own dark
        // mode does) so ordinary white emails turn dark; text and links are
        // written pre-inverted so they land exactly on the theme colours.
        ("content-filter", if dark { "invert(1) hue-rotate(180deg)".into() } else { "none".into() }),
        ("content-text", if dark { pre_inverted(text).css() } else { text.css() }),
        ("content-link", if dark { pre_inverted(accent).css() } else { accent.css() }),
    ]
}

/// WCAG AA checks. Returns human-readable warnings (never fatal).
pub fn contrast_warnings(t: &Theme) -> Vec<String> {
    let k = &t.colors;
    let base = if t.is_dark() { BLACK } else { WHITE };
    let bg = C::from(k.background).over(base);
    let surface = C::from(k.surface).over(bg);
    let accent = C::from(k.accent).over(bg);
    let sel = C::from(k.selection).over(surface);
    let checks: [(&str, C, C, f32); 6] = [
        ("text on background", C::from(k.text).over(bg), bg, 4.5),
        ("text on surface", C::from(k.text).over(surface), surface, 4.5),
        ("text_muted on background", C::from(k.text_muted).over(bg), bg, 4.5),
        ("on_accent on accent", C::from(k.on_accent).over(accent), accent, 4.5),
        ("selection_text on selection", C::from(k.selection_text).over(sel), sel, 4.5),
        // Faint text is used for hints/placeholders: AA large-text level is the bar.
        ("text_faint on background", C::from(k.text_faint).over(bg), bg, 3.0),
    ];
    checks
        .iter()
        .filter_map(|(what, fg, bg, min)| {
            let r = contrast(*fg, *bg);
            (r < *min).then(|| format!("{}: {what} contrast {r:.2}:1 is below WCAG AA {min}:1", t.id))
        })
        .collect()
}

/// Theme ids end up inside a CSS attribute selector and JS, so keep them plain.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// If a theme's selection is its accent (with some opacity), or a solid colour
/// close to the accent's hue, returns that opacity (1.0 for solid). A custom
/// accent then recolours the selection too. None = selection is neutral.
pub fn selection_accent_alpha(t: &Theme) -> Option<f32> {
    let s = t.colors.selection;
    let a = t.colors.accent;
    if (s.r, s.g, s.b) == (a.r, a.g, a.b) {
        return Some((s.a as f32 / 255.0 * 100.0).round() / 100.0);
    }
    let hue = |c: motion_theme::Rgba| {
        let (r, g, b) = (c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0);
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        let ch = mx - mn;
        if ch < 0.2 {
            return None;
        }
        let h = if mx == r { ((g - b) / ch).rem_euclid(6.0) } else if mx == g { (b - r) / ch + 2.0 } else { (r - g) / ch + 4.0 };
        Some(h * 60.0)
    };
    match (hue(s), hue(a)) {
        (Some(hs), Some(ha)) if s.a == 255 && { let d = (hs - ha).abs(); d.min(360.0 - d) < 20.0 } => Some(1.0),
        _ => None,
    }
}
