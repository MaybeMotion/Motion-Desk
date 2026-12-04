// MotionDesk scroll helper (top frame). Two markers, set on the element that
// scrolls (the ticket list), never on <html>: a change on <html> restyles the
// whole page, which made the start of every scroll hitch.
//  - data-motion-scrolling: on while a scroll is in progress, off at scrollend.
//    Rows ignore the pointer meanwhile (85-hover.css), so rows sliding under a
//    still mouse don't each start a hover effect.
//  - data-motion-scrolled: on from the first scroll until a click or key
//    press. Zoho's lists create rows as they scroll into view; those must not
//    play the entrance animation (65-transitions.css). A click (opening a view,
//    a ticket ...) clears it, so the next view still animates in.
(() => {
const Q = "data-motion-scrolled", S = "data-motion-scrolling";
let el = null;
const on = (t, n) => t.hasAttribute(n) || t.setAttribute(n, "");
addEventListener("scroll", (e) => {
const t = e.target;
if (t.nodeType !== 1) return;
if (el !== t) { el && el.removeAttribute(Q); el = t; }
on(t, Q); on(t, S);
}, { capture: true, passive: true });
addEventListener("scrollend", (e) => e.target.nodeType === 1 && e.target.removeAttribute(S), true);
for (const n of ["pointerdown", "keydown"]) addEventListener(n, () => el && el.removeAttribute(Q), true);
})();
