// MotionDesk popup. Settings live in chrome.storage.local under "motiondesk";
// every Zoho Desk tab and frame picks changes up through storage.onChanged.
const K = "motiondesk";
const root = document.documentElement;
const grid = document.getElementById("themes");
const anim = document.getElementById("anim");
const compact = document.getElementById("compact");
const off = document.getElementById("off");
const swatches = document.getElementById("swatches");
const picker = document.getElementById("picker");
const resetAccent = document.getElementById("reset-accent");
let state = { theme: MD_DEFAULT, anim: true, compact: false, accent: null, vars: null };

// ---- colour maths (same formulas as build-tool/src/tokens.rs) ----------
const hex2 = (h) => { h = h.replace("#", ""); return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16) / 255); };
const css = (c, a) => "#" + c.map((v) => Math.round(Math.min(1, Math.max(0, v)) * 255).toString(16).padStart(2, "0")).join("") +
  (a === undefined ? "" : Math.round(a * 255).toString(16).padStart(2, "0"));
const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
const lum = (c) => { const f = (v) => (v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4)); return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]); };
const contrast = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
// Colour that `filter: invert(1) hue-rotate(180deg)` turns into `t`.
const preInverted = (t) => {
  const m = [[-0.574, 1.43, 0.144], [0.426, 0.43, 0.144], [0.426, 1.43, -0.856]];
  return m.map((r) => 1 - Math.min(1, Math.max(0, r[0] * t[0] + r[1] * t[1] + r[2] * t[2])));
};
function accentVars(accentHex, theme) {
  const dark = theme.dark;
  const a = hex2(accentHex), W = [1, 1, 1], B = [0, 0, 0];
  const onAccent = contrast(W, a) >= contrast([0.07, 0.07, 0.09], a) ? W : [0.07, 0.07, 0.09];
  // Themes whose selection is their accent (Daylight, Aurora, Ember ...):
  // recolour the selection the same way (same opacity over the surface).
  const sel = {};
  if (theme.selAlpha != null) {
    const s = theme.selAlpha >= 1 ? a : mix(hex2(theme.surface), a, theme.selAlpha);
    sel.sel = css(s);
    if (theme.selAlpha >= 0.6) sel["sel-text"] = css(onAccent);
  }
  return {
    ...sel,
    accent: css(a),
    "accent-hover": css(mix(a, dark ? W : B, 0.12)),
    "accent-pressed": css(mix(a, B, 0.16)),
    "accent-soft": css(a, dark ? 0.22 : 0.18),
    "accent-ring": css(a, 0.45),
    "on-accent": css(onAccent),
    "content-link": css(dark ? preInverted(a) : a),
  };
}
const themeOf = (id) => MD_THEMES.find((t) => t.id === id) || MD_THEMES.find((t) => t.id === MD_DEFAULT);

// ---- UI -----------------------------------------------------------------
function card(t) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "card";
  b.setAttribute("role", "radio");
  b.dataset.id = t.id;
  b.dataset.motionTheme = t.id;
  b.innerHTML = '<span class="mini" aria-hidden="true"><i class="bar"></i><i class="nav"></i><i class="r"></i><i class="r sel"></i><i class="r"></i><i class="btn"></i></span><span class="name"></span>';
  b.querySelector(".name").textContent = t.name;
  b.addEventListener("click", () => set({ theme: t.id }));
  return b;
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

function render() {
  const shown = state.theme === "off" ? MD_DEFAULT : state.theme;
  root.dataset.motionTheme = shown;
  root.dataset.motionAnim = state.anim ? "on" : "off";
  for (const k of ["accent", "accent-hover", "accent-pressed", "accent-soft", "accent-ring", "on-accent", "content-link", "sel", "sel-text"]) {
    if (state.vars && state.vars[k]) root.style.setProperty("--md-" + k, state.vars[k]);
    else root.style.removeProperty("--md-" + k);
  }
  for (const c of grid.children) c.setAttribute("aria-checked", String(c.dataset.id === state.theme));
  const current = (state.accent || themeOf(shown).accent).toLowerCase();
  for (const s of swatches.querySelectorAll(".swatch")) s.setAttribute("aria-pressed", String(s.style.getPropertyValue("--c").toLowerCase() === current));
  picker.value = current.slice(0, 7);
  resetAccent.hidden = !state.accent;
  anim.checked = state.anim;
  compact.checked = state.compact;
  off.setAttribute("aria-pressed", String(state.theme === "off"));
}

function set(patch) {
  state = { ...state, ...patch };
  // Derived accent shades depend on the theme (light/dark), so recompute.
  state.vars = state.accent ? accentVars(state.accent, themeOf(state.theme === "off" ? MD_DEFAULT : state.theme)) : null;
  render();
  chrome.storage.local.set({ [K]: state });
}

for (const t of MD_THEMES) grid.appendChild(card(t));
const seen = new Set();
for (const t of MD_THEMES) {
  const c = t.accent.slice(0, 7).toLowerCase();
  if (!seen.has(c)) { seen.add(c); swatches.insertBefore(swatch(c, t.name), picker.parentElement); }
}
picker.addEventListener("input", () => set({ accent: picker.value }));
resetAccent.addEventListener("click", () => set({ accent: null }));
anim.addEventListener("change", () => set({ anim: anim.checked }));
compact.addEventListener("change", () => set({ compact: compact.checked }));
off.addEventListener("click", () => set({ theme: state.theme === "off" ? MD_DEFAULT : "off" }));
chrome.storage.local.get(K, (r) => {
  if (r && r[K]) state = { ...state, ...r[K] };
  render();
});
render();
