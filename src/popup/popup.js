// MotionDesk popup. Settings live in chrome.storage.local under "motiondesk";
// every Zoho Desk tab and frame picks changes up through storage.onChanged.
// Colour overrides are computed here once and stored per theme (varsBy), so
// the content script only has to apply them.
const K = "motiondesk";
const $ = (id) => document.getElementById(id);
const root = document.documentElement;
const grid = $("themes"), swatches = $("swatches"), picker = $("picker");
let filter = "all";
let state = { theme: MD_DEFAULT, anim: true, compact: "off", trans: "slide", themefx: "circle", speed: "normal", font: "", hover: "pill", glow: "off", glass: "", polish: true, glowstyle: "", glowtone: "", texture: "", corners: "", badge: "", avatar: "", rows: "", scroll: "", topline: "", accent: null, daily: "off", custom: null, varsBy: null, rot: null, attrs: null, pool: null };
// Transitions "Random" picks from (content.js chooses one per page load).
// Look options stored as-is ("" = Zoho's own / the default) and passed
// straight through as data-motion-* attributes.
const PASS = ["glass", "glowstyle", "glowtone", "texture", "corners", "badge", "avatar", "rows", "scroll", "topline"];
// What "Surprise me" picks from (theme and accent are kept).
const SURPRISE = {
  trans: ["slide", "fade", "zoom", "circle", "wipe", "wave", "split", "tilt", "spring", "flip", "drop", "swoop", "unfold", "glide"],
  hover: ["pill", "lift", "glow", "nudge", "outline", "underline", "shine", "gradient", "neon", "spotlight"],
  themefx: ["circle", "centre", "fade", "wipe", "blinds", "zoom"],
  glow: ["soft", "vivid", "intense"], glowstyle: ["", "aurora", "spotlight", "mesh", "horizon", "halo", "split"],
  glowtone: ["", "duo", "triad", "warm", "cool"], texture: ["", "", "grain", "dots", "grid", "lines"],
  glass: ["on", "clear", "tint", "neon", "aurora"], corners: ["", "sharp", "round", "pill"], badge: ["", "soft", "solid", "pill", "dot"],
  avatar: ["", "squircle", "square"], rows: ["", "zebra", "borderless"], topline: ["", "line", "gradient", "glow"],
};
// Settings that "Copy settings" carries (derived values are rebuilt).
const SAVED = ["theme", "anim", "compact", "trans", "themefx", "speed", "font", "hover", "glow", "polish", "accent", "daily", "custom", ...PASS];
const TRANSITIONS = ["slide", "fade", "zoom", "circle", "wipe", "wave", "split", "tilt", "spring", "flip", "drop", "swoop", "unfold", "glide"];

// ---- colour maths (mirrors build-tool/src/color.rs + tokens.rs) ---------
const W = [1, 1, 1, 1], B = [0, 0, 0, 1];
const parse = (h) => { h = h.replace("#", ""); const n = (i) => parseInt(h.slice(i, i + 2), 16) / 255; return [n(0), n(2), n(4), h.length >= 8 ? n(6) : 1]; };
const q = (v) => Math.round(Math.min(1, Math.max(0, v)) * 255);
const css = (c) => {
  const [r, g, b, a] = c.map(q);
  const hx = (v) => v.toString(16).padStart(2, "0");
  if (a === 255) return [r, g, b].every((v) => v >> 4 === (v & 15)) ? "#" + [r, g, b].map((v) => (v & 15).toString(16)).join("") : "#" + hx(r) + hx(g) + hx(b);
  return "#" + hx(r) + hx(g) + hx(b) + hx(a);
};
const over = (c, u) => [0, 1, 2].map((i) => c[i] * c[3] + u[i] * (1 - c[3])).concat(1);
const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
const alpha = (c, a) => [c[0], c[1], c[2], Math.min(1, Math.max(0, a))];
const lum = (c) => { const f = (v) => (v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4)); return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]); };
const contrast = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
// Colour that `filter: invert(1) hue-rotate(180deg)` turns into `t`.
const preInverted = (t) => {
  const m = [[-0.574, 1.43, 0.144], [0.426, 0.43, 0.144], [0.426, 1.43, -0.856]];
  return m.map((r) => 1 - Math.min(1, Math.max(0, r[0] * t[0] + r[1] * t[1] + r[2] * t[2]))).concat(t[3]);
};
const px = (v) => { v = Math.round(v * 10) / 10; return v === 0 ? "0" : v + "px"; };

// Every --md-* token for a theme: the same formulas as tokens.rs.
function deriveTokens(k, style, dark) {
  const P = (n) => parse(k[n]);
  const bg = over(P("background"), dark ? B : W);
  const surface = over(P("surface"), bg), text = over(P("text"), bg), accent = over(P("accent"), bg);
  const toward = dark ? W : B;
  const elevated = dark ? mix(surface, W, 0.035) : mix(bg, W, 0.85);
  const sel = over(P("selection"), surface);
  const border = P("border");
  const shadowA = Math.min(1, Math.max(0, style.shadow)) * (dark ? 0.75 : 0.4);
  const radius = Math.min(32, Math.max(0, style.corner_radius));
  return {
    bg: css(bg), surface: css(surface), "surface-hover": css(over(alpha(text, 0.06), surface)), elevated: css(elevated),
    input: css(dark ? mix(bg, surface, 0.55) : mix(bg, W, 0.9)),
    hover: css(over(alpha(text, dark ? 0.06 : 0.05), bg)), pressed: css(over(alpha(text, dark ? 0.1 : 0.09), bg)),
    text: css(text), "text-muted": css(over(P("text_muted"), bg)), "text-faint": css(over(P("text_faint"), bg)),
    accent: css(accent), "accent-hover": css(mix(accent, toward, 0.12)), "accent-pressed": css(mix(accent, B, 0.16)),
    "accent-soft": css(alpha(accent, dark ? 0.22 : 0.18)), "accent-ring": css(alpha(accent, 0.45)),
    "on-accent": css(over(P("on_accent"), accent)),
    sel: css(sel), "sel-hover": css(over(alpha(text, 0.04), sel)),
    "sel-text": css(over(P("selection_text"), sel)), "sel-text-muted": css(over(P("selection_text_muted"), sel)),
    border: css(over(border, bg)), "border-strong": css(over(alpha(border, Math.min(1, border[3] * 2)), bg)),
    danger: css(over(P("danger"), bg)), "danger-soft": css(alpha(P("danger"), 0.16)),
    success: css(over(P("success"), bg)), "success-soft": css(alpha(P("success"), 0.16)),
    glass: css(alpha(bg, Math.min(1, Math.max(0, style.glass_opacity)))),
    "elevated-glass": css(alpha(elevated, Math.min(0.9, Math.max(0.55, Math.min(1, Math.max(0, style.glass_opacity)))))),
    tooltip: css(dark ? mix(elevated, W, 0.08) : text), "tooltip-text": css(dark ? text : bg),
    scroll: css(over(alpha(text, dark ? 0.18 : 0.22), bg)), "scroll-hover": css(over(alpha(text, dark ? 0.32 : 0.36), bg)),
    radius: px(radius), "radius-sm": px(Math.round(radius * 0.57)), "radius-xs": px(Math.round(radius * 0.36)),
    shadow: "0 12px 32px " + css(alpha(B, shadowA)), "shadow-sm": "0 2px 8px " + css(alpha(B, shadowA * 0.6)),
    scheme: dark ? "dark" : "light",
    "content-filter": dark ? "invert(1) hue-rotate(180deg)" : "none",
    "content-text": css(dark ? preInverted(text) : text), "content-link": css(dark ? preInverted(accent) : accent),
  };
}

// A whole Motion palette from just a background and an accent.
function makeTheme(bgHex, accentHex) {
  const bg = parse(bgHex), acc = parse(accentHex);
  const dark = lum(bg) < 0.22;
  const text = dark ? mix(W, bg, 0.07) : mix([0.09, 0.09, 0.11, 1], bg, 0.04);
  const ink = [0.07, 0.07, 0.09, 1];
  const colors = {
    background: css(bg), surface: css(mix(bg, dark ? W : B, dark ? 0.075 : 0.06)),
    text: css(text), text_muted: css(mix(text, bg, 0.34)), text_faint: css(mix(text, bg, dark ? 0.5 : 0.45)),
    accent: css(acc), on_accent: css(contrast(W, acc) >= contrast(ink, acc) ? W : ink),
    selection: css(alpha(acc, 0.13)), selection_text: css(text), selection_text_muted: css(mix(text, bg, 0.3)),
    border: dark ? "#ffffff14" : "#0000001a", danger: dark ? "#ff5c6c" : "#d92d3f", success: dark ? "#3dd68c" : "#14a05a",
  };
  return { id: "custom", name: "Yours", dark, colors, style: { corner_radius: 14, glass_opacity: 0.75, shadow: dark ? 0.55 : 0.32 }, accent: colors.accent, selAlpha: 0.13, surface: colors.surface };
}

// Custom accent on a given theme (accent-derived tokens + accent-tied selection).
function accentVars(accentHex, theme) {
  const dark = theme.dark, a = parse(accentHex);
  const ink = [0.07, 0.07, 0.09, 1];
  const onAccent = contrast(W, a) >= contrast(ink, a) ? W : ink;
  const v = {
    accent: css(a), "accent-hover": css(mix(a, dark ? W : B, 0.12)), "accent-pressed": css(mix(a, B, 0.16)),
    "accent-soft": css(alpha(a, dark ? 0.22 : 0.18)), "accent-ring": css(alpha(a, 0.45)),
    "on-accent": css(onAccent), "content-link": css(dark ? preInverted(a) : a),
  };
  if (theme.selAlpha != null) {
    v.sel = css(theme.selAlpha >= 1 ? a : mix(parse(theme.surface), a, theme.selAlpha));
    if (theme.selAlpha >= 0.6) v["sel-text"] = css(onAccent);
  }
  return v;
}

const allThemes = () => (state.custom ? MD_THEMES.concat(makeTheme(state.custom.bg, state.custom.accent)) : MD_THEMES);
const themeOf = (id) => allThemes().find((t) => t.id === id) || MD_THEMES.find((t) => t.id === MD_DEFAULT);
const today = () => (state.rot && state.rot.length ? state.rot[Math.floor((Date.now() - new Date().getTimezoneOffset() * 6e4) / 864e5) % state.rot.length] : state.theme);

// Everything the content script needs, derived from the user's choices.
function derive() {
  const list = allThemes();
  state.rot = state.daily === "off" ? null : list.filter((t) => state.daily === "all" || (state.daily === "dark") === t.dark).map((t) => t.id);
  const varsBy = {};
  for (const t of list) {
    const v = t.id === "custom" ? deriveTokens(t.colors, t.style, t.dark) : {};
    if (state.accent) Object.assign(v, accentVars(state.accent, t));
    if (Object.keys(v).length) varsBy[t.id] = v;
  }
  state.varsBy = Object.keys(varsBy).length ? varsBy : null;
  // Ready-made data-motion-* attributes for content.js (empty = removed).
  state.attrs = {
    anim: state.anim ? "on" : "off", compact: state.compact, trans: state.trans, themefx: state.themefx === "circle" ? "" : state.themefx, speed: state.speed,
    font: state.font, hover: state.hover === "pill" ? "" : state.hover, glow: state.glow === "off" ? "" : state.glow, polish: state.polish === false ? "off" : "",
    ...Object.fromEntries(PASS.map((k) => [k, state[k] || ""])),
  };
  state.pool = state.trans === "random" ? TRANSITIONS : null;
}

// ---- UI -------------------------------------------------------------------
const MINI = '<span class="mini" aria-hidden="true"><i class="bar"></i><i class="nav"></i><i class="r"></i><i class="r sel"></i><i class="r"></i><i class="btn"></i></span><span class="name"></span>';
function card(t) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "card";
  b.setAttribute("role", "radio");
  b.dataset.id = t.id;
  b.dataset.kind = t.dark ? "dark" : "light";
  b.dataset.motionTheme = t.id;
  b.innerHTML = MINI;
  b.querySelector(".name").textContent = t.name;
  b.title = t.name;
  b.addEventListener("click", () => set({ theme: t.id, daily: "off" }));
  return b;
}
function paintCustomCard() {
  let c = grid.querySelector('[data-id="custom"]');
  if (!state.custom) { c && c.remove(); return; }
  const t = makeTheme(state.custom.bg, state.custom.accent);
  if (!c) { c = card(t); c.classList.add("yours"); grid.prepend(c); }
  c.dataset.kind = t.dark ? "dark" : "light";
  const v = deriveTokens(t.colors, t.style, t.dark);
  for (const k in v) c.style.setProperty("--md-" + k, v[k]);
}
function previewMaker() {
  const t = makeTheme($("c-bg").value, $("c-accent").value);
  const v = deriveTokens(t.colors, t.style, t.dark);
  const el = $("custom-card");
  el.innerHTML = MINI;
  el.querySelector(".name").textContent = t.dark ? "Dark" : "Light";
  for (const k in v) el.style.setProperty("--md-" + k, v[k]);
}
function swatch(color, label) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "swatch";
  b.style.setProperty("--c", color);
  b.title = label;
  b.setAttribute("aria-label", "Accent " + label);
  b.addEventListener("click", () => set({ accent: color }));
  return b;
}
const segs = { trans: $("trans"), themefx: $("themefx"), speed: $("speed"), font: $("font"), hover: $("hover"), compact: $("compact"), glow: $("glow"), ...Object.fromEntries(PASS.map((k) => [k, $(k)])) };

function render() {
  const shown = state.theme === "off" ? MD_DEFAULT : today();
  root.dataset.motionTheme = shown;
  root.dataset.motionAnim = state.anim ? "on" : "off";
  for (let i = root.style.length; i--;) if (root.style[i].startsWith("--md-")) root.style.removeProperty(root.style[i]);
  const v = state.varsBy && state.varsBy[shown];
  for (const k in v) root.style.setProperty("--md-" + k, v[k]);
  paintCustomCard();
  for (const c of grid.children) {
    c.setAttribute("aria-checked", String(c.dataset.id === shown));
    c.hidden = filter !== "all" && c.dataset.kind !== filter;
  }
  for (const b of document.querySelectorAll("[data-filter]")) b.setAttribute("aria-selected", String(b.dataset.filter === filter));
  const current = (state.accent || themeOf(shown).accent).toLowerCase().slice(0, 7);
  for (const s of swatches.querySelectorAll(".swatch:not(.custom)")) s.setAttribute("aria-pressed", String(s.style.getPropertyValue("--c").toLowerCase() === current));
  picker.value = current;
  $("reset-accent").hidden = !state.accent;
  $("anim").checked = state.anim;
  $("polish").checked = state.polish !== false;
  $("daily").value = state.daily;
  $("off").setAttribute("aria-pressed", String(state.theme === "off"));
  for (const [key, el] of Object.entries(segs)) for (const b of el.children) b.setAttribute("aria-checked", String(b.dataset.v === (state[key] || "")));
}

function set(patch) {
  state = { ...state, ...patch };
  derive();
  render();
  chrome.storage.local.set({ [K]: state });
}

// Build the static parts.
for (const t of MD_THEMES) grid.appendChild(card(t));
const seen = new Set();
for (const t of MD_THEMES) {
  const c = t.accent.slice(0, 7).toLowerCase();
  if (!seen.has(c)) { seen.add(c); swatches.insertBefore(swatch(c, t.name), picker.parentElement); }
}
for (const [key, el] of Object.entries(segs)) {
  el.addEventListener("click", (e) => {
    const b = e.target.closest("button");
    if (!b) return;
    // Choosing a transition style or speed means you want to see it:
    // switch Animations back on if it was off.
    set(key === "trans" || key === "speed" ? { [key]: b.dataset.v, anim: true } : { [key]: b.dataset.v });
  });
}
for (const b of document.querySelectorAll("[data-filter]")) b.addEventListener("click", () => { filter = b.dataset.filter; render(); });
$("shuffle").addEventListener("click", () => {
  const pool = allThemes().filter((t) => (filter === "all" || (filter === "dark") === t.dark) && t.id !== state.theme);
  if (pool.length) set({ theme: pool[Math.floor(Math.random() * pool.length)].id, daily: "off" });
});
$("daily").addEventListener("change", () => set({ daily: $("daily").value }));
picker.addEventListener("input", () => set({ accent: picker.value }));
$("reset-accent").addEventListener("click", () => set({ accent: null }));
$("anim").addEventListener("change", () => set({ anim: $("anim").checked }));
const pickOne = (a) => a[Math.floor(Math.random() * a.length)];
$("surprise").addEventListener("click", () => set({ ...Object.fromEntries(Object.entries(SURPRISE).map(([k, v]) => [k, pickOne(v)])), anim: true, polish: true }));
$("reset").addEventListener("click", () => set({ anim: true, compact: "off", trans: "slide", themefx: "circle", speed: "normal", font: "", hover: "pill", glow: "off", polish: true, accent: null, daily: "off", ...Object.fromEntries(PASS.map((k) => [k, ""])) }));
$("export").addEventListener("click", async () => {
  const text = JSON.stringify({ motiondesk: 1, ...Object.fromEntries(SAVED.map((k) => [k, state[k]])) });
  try { await navigator.clipboard.writeText(text); $("export").textContent = "Copied ✓"; }
  catch { $("import-box").hidden = false; $("import-text").value = text; $("import-text").select(); $("import-msg").textContent = "Copy this text"; }
  setTimeout(() => ($("export").textContent = "Copy settings"), 1600);
});
$("import").addEventListener("click", () => { $("import-box").hidden = !$("import-box").hidden; $("import-text").focus(); });
$("import-apply").addEventListener("click", () => {
  try {
    const v = JSON.parse($("import-text").value);
    if (!v || v.motiondesk !== 1) throw 0;
    set(Object.fromEntries(SAVED.filter((k) => k in v).map((k) => [k, v[k]])));
    if (state.custom) { $("c-bg").value = state.custom.bg; $("c-accent").value = state.custom.accent; previewMaker(); }
    $("import-msg").textContent = "Applied ✓"; $("import-text").value = "";
  } catch { $("import-msg").textContent = "That isn't copied MotionDesk settings"; }
});
$("polish").addEventListener("change", () => set({ polish: $("polish").checked }));
$("off").addEventListener("click", () => set({ theme: state.theme === "off" ? MD_DEFAULT : "off", daily: "off" }));
$("c-bg").addEventListener("input", previewMaker);
$("c-accent").addEventListener("input", previewMaker);
$("use-custom").addEventListener("click", () => set({ custom: { bg: $("c-bg").value, accent: $("c-accent").value }, theme: "custom", daily: "off", accent: null }));

chrome.storage.local.get(K, (r) => {
  if (r && r[K]) state = { ...state, ...r[K] };
  // Older versions stored Compact as true/false.
  if (state.compact === true) state.compact = "on";
  if (state.compact === false) state.compact = "off";
  // Older versions stored Glass menus as true/false.
  if (state.glass === true) state.glass = "on";
  if (state.glass === false) state.glass = "";
  if (state.custom) { $("c-bg").value = state.custom.bg; $("c-accent").value = state.custom.accent; }
  derive();
  render();
  previewMaker();
});
render();
previewMaker();
