// The spirit page (S-A to S-C): applies the view's classes, mounts the bubble, and reports the
// bubble's size and the pixel ratio so Rust can size and shape the transparent window. The
// window's shape draws only the spirit and the bubble, so errors are shown inside the bubble.
import { renderBubble, stageClasses, spiritClasses, measureBubble, makeReporter, makeViewGate } from "./spirit_render.js";
import { panelKey } from "./render.js";
import { mount, applyAppearance, applyBubbleWidth, onPanelKey } from "./mount.js";
import { setStrings, applyLabels, language } from "./strings.js";
import { getView, act, onView, getStrings } from "./bridge.js";

const stage = document.getElementById("stage");
const spirit = document.getElementById("spirit");
const bubble = document.getElementById("bubble");
let lastView = null;
let lastError = "";
const gate = makeViewGate();
const reporter = makeReporter((a) => act(a).catch(() => {}));

async function loadStrings() {
  const s = await getStrings();
  setStrings(s.language, s.strings);
  applyLabels(document);
}

function fail(e) {
  lastError = String(e);
  if (lastView) show(lastView);
}

function send(a) {
  return act(a).then((v) => {
    lastError = "";
    show(v);
  }, fail);
}

function onAction(a) {
  // the spirit stays at its anchor (owner decision D4): no drag
  if (a.action === "drag_start") return undefined;
  return send(a);
}

/** The collapsed bubble's size in CSS pixels (0 × 0 without one) and the pixel ratio. */
function report() {
  const sp = (lastView && lastView.spirit) || {};
  const open = !bubble.hidden && !sp.expanded;
  const m = open ? measureBubble(bubble) : { w: 0, h: 0 };
  reporter({ open, w: m.w, h: m.h, scale: window.devicePixelRatio || 1, openSeq: sp.open_seq });
}

async function show(view) {
  lastView = view;
  if (view.language && view.language !== language()) await loadStrings().catch(() => {});
  applyAppearance(document.documentElement, view.appearance);
  const sp = view.spirit || {};
  applyBubbleWidth(document.documentElement, sp.bubble_width);
  stage.className = stageClasses(sp);
  spirit.className = spiritClasses(sp);
  const d = renderBubble(view, lastError);
  if (!d) {
    bubble.hidden = true;
    bubble.className = "bubble";
    bubble.replaceChildren();
  } else {
    bubble.hidden = false;
    bubble.className = sp.expanded ? "bubble expanded" : "bubble";
    mount(document, bubble, d, onAction, sp.open_seq);
  }
  report();
}

// Enter in a typed bound commits it before the search (audit); Escape and Enter otherwise
document.addEventListener("keydown", (ev) => onPanelKey(ev, panelKey, send));

// mixed DPI: a move to a monitor with another scale resizes the page and changes the pixel
// ratio; report again so Rust sizes the window for it
window.addEventListener("resize", report);
function watchScale() {
  const q = window.matchMedia(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
  q.addEventListener(
    "change",
    () => {
      report();
      watchScale();
    },
    { once: true },
  );
}
watchScale();

onView((v) => {
  gate.fromEvent();
  show(v);
});
// the pixel ratio reaches Rust even before the first view, and the view is fetched even when
// the strings cannot be loaded
report();
loadStrings()
  .catch(() => {})
  .then(getView)
  .then((v) => {
    if (gate.fromFetch()) show(v);
  }, fail);
