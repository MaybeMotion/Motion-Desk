// MotionDesk scroll marker. Zoho's lists create rows as they scroll into view;
// those rows must not play the entrance animation (it made them appear to
// load late). While data-motion-scrolled is on <html>, 65-transitions.css
// skips row animations. A click or key press (opening a view, a ticket ...)
// clears it, so the next view still animates in.
(() => {
const d = document.documentElement, Q = "data-motion-scrolled";
addEventListener("scroll", () => d.hasAttribute(Q) || d.setAttribute(Q, ""), { capture: true, passive: true });
for (const e of ["pointerdown", "keydown"]) addEventListener(e, () => d.removeAttribute(Q), true);
})();
