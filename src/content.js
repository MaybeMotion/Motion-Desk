// MotionDesk content script. Runs at document_start in every Zoho Desk frame.
// It sets three attributes (and, with a custom accent, a few colour
// variables) on <html>; all styling is in motiondesk.css.
// Must stay < 2 KB after build: no frameworks, no timers, no observers.
(() => {
const d = document.documentElement;
if (!d) return;
const K = "motiondesk";
// Accent-derived tokens the popup computes for a custom accent colour.
const V = ["accent", "accent-hover", "accent-pressed", "accent-soft", "accent-ring", "on-accent", "content-link", "sel", "sel-text"];
const apply = (doc, s) => {
const h = doc.documentElement;
s = s || {};
const t = s.theme || "__DEFAULT_THEME__";
if (t === "off") delete h.dataset.motionTheme;
else h.dataset.motionTheme = t;
h.dataset.motionAnim = s.anim === false ? "off" : "on";
h.dataset.motionCompact = s.compact ? "on" : "off";
for (const k of V) {
const v = s.vars && s.vars[k];
if (v) h.style.setProperty("--md-" + k, v);
else h.style.removeProperty("--md-" + k);
}
};
// This frame and every same-origin frame inside it (editor, Knowledge Base).
const all = (doc, s) => {
apply(doc, s);
for (const f of doc.querySelectorAll("iframe")) {
try { all(f.contentDocument, s); } catch (e) {}
}
};
const save = (s) => {
try { localStorage.setItem(K, JSON.stringify(s)); } catch (e) {}
};
let top = false;
try { top = window.top === window || !window.top.document; } catch (e) { top = true; }
// 1. Synchronous: last settings cached in this origin's localStorage, so the
//    very first paint is already themed (no flash of Zoho's own colours).
let cur = null;
try { cur = JSON.parse(localStorage.getItem(K)); } catch (e) {}
apply(document, cur);
// 2. Authoritative copy from chrome.storage (async, normally < 1 frame).
chrome.storage.local.get(K, (r) => {
const s = r && r[K];
if (!s || JSON.stringify(s) === JSON.stringify(cur)) return;
cur = s;
apply(document, s);
save(s);
});
// 3. Live updates from the popup. The top frame updates itself and its
//    same-origin frames together, inside a view transition when the theme
//    changes, so everything is revealed in one smooth circle.
chrome.storage.onChanged.addListener((c, area) => {
if (area !== "local" || !c[K] || !top) return;
const s = c[K].newValue || {};
const old = cur || {};
cur = s;
save(s);
const go = () => all(document, s);
if (document.startViewTransition && s.anim !== false && (old.theme !== s.theme || JSON.stringify(old.vars) !== JSON.stringify(s.vars)) && !matchMedia("(prefers-reduced-motion: reduce)").matches) document.startViewTransition(go);
else go();
});
})();
