// MotionDesk content script. Runs at document_start in every Zoho Desk frame.
// It sets data-motion-* attributes (and, for a custom accent or your own
// theme, colour variables) on <html>; all styling is in motiondesk.css.
// The popup stores the attributes ready-made (s.attrs), so new options cost
// this script nothing. Must stay < 2 KB after build: no timers, no observers.
(() => {
const d = document.documentElement;
if (!d) return;
const K = "motiondesk", J = JSON.stringify;
// Theme of the day: rot is the list to rotate through, one per calendar day.
const pick = (s) => s.rot && s.rot.length ? s.rot[Math.floor((Date.now() - new Date().getTimezoneOffset() * 6e4) / 864e5) % s.rot.length] : s.theme || "__DEFAULT_THEME__";
// "Random" transition: a different one from the pool on each page load.
const rnd = (s) => s.pool && s.pool[Math.floor(Math.random() * s.pool.length)];
let tr = null;
const apply = (doc, s) => {
const h = doc.documentElement;
s = s || {};
const t = pick(s);
const a = { anim: s.anim === false ? "off" : "on", compact: s.compact ? "on" : "off", ...s.attrs, theme: t === "off" ? "" : t };
if (a.trans === "random") a.trans = tr || (tr = rnd(s));
const P = "data-motion-";
for (const n of [...h.attributes]) if (n.name.startsWith(P) && !a[n.name.slice(12)]) h.removeAttribute(n.name);
for (const k in a) if (a[k]) h.setAttribute(P + k, a[k]);
// Colour overrides for this theme (custom accent, your own theme): clear
// the previous ones, then set the new ones.
const st = h.style;
for (let i = st.length; i--;) if (st[i].startsWith("--md-")) st.removeProperty(st[i]);
const v = s.varsBy && s.varsBy[t];
for (const k in v) st.setProperty("--md-" + k, v[k]);
};
// This frame and every same-origin frame inside it (editor, Knowledge Base).
const all = (doc, s) => {
apply(doc, s);
for (const f of doc.querySelectorAll("iframe")) {
try { all(f.contentDocument, s); } catch {}
}
};
const save = (s) => {
try { localStorage.setItem(K, J(s)); } catch {}
};
let top = false;
try { top = window.top === window || !window.top.document; } catch { top = true; }
// 1. Synchronous: last settings cached in this origin's localStorage, so the
//    very first paint is already themed (no flash of Zoho's own colours).
let cur = null;
try { cur = JSON.parse(localStorage.getItem(K)); } catch {}
apply(document, cur);
// 2. Authoritative copy from chrome.storage (async, normally < 1 frame).
chrome.storage.local.get(K, (r) => {
const s = r && r[K];
if (!s || J(s) == J(cur)) return;
cur = s;
apply(document, s);
save(s);
});
// 3. Live updates from the popup. The top frame updates itself and its
//    same-origin frames together, inside a view transition when the colours
//    change, so everything is revealed in one smooth circle.
chrome.storage.onChanged.addListener((c, area) => {
if (area != "local" || !c[K] || !top) return;
const s = c[K].newValue || {};
const o = cur || {};
cur = s;
tr = null;
save(s);
const go = () => all(document, s);
// No view transition in a hidden tab (it can't render, so it times out and
// the change would be lost); if one is skipped or fails, apply directly.
if (document.startViewTransition && s.anim !== false && !document.hidden && (pick(o) != pick(s) || J(o.varsBy) != J(s.varsBy)) && !matchMedia("(prefers-reduced-motion:reduce)").matches) {
const v = document.startViewTransition(go);
v.ready.catch(go); v.finished.catch(go);
} else go();
});
})();
