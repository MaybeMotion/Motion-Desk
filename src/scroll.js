// MotionDesk scroll helper (top frame). Zoho's lists create rows as they
// scroll into view; those must not play the entrance animation
// (65-transitions.css). data-motion-scrolled goes on the element that
// scrolled (never <html>: a change there restyles the whole page) at its first
// scroll and stays until a click or key press, so the next view still animates
// in. It is set once per scroll session, not per frame: an attribute that
// flips at every scroll start / end (tried, to switch row hover off while
// scrolling) restyled the list each time and made scrolling ~2x slower.
(() => {
const Q = "data-motion-scrolled";
let el = null;
addEventListener("scroll", (e) => {
const t = e.target;
if (t.nodeType !== 1 || (el === t && t.hasAttribute(Q))) return;
el && el.removeAttribute(Q);
(el = t).setAttribute(Q, "");
}, { capture: true, passive: true });
for (const n of ["pointerdown", "keydown"]) addEventListener(n, () => el && el.removeAttribute(Q), true);
})();
