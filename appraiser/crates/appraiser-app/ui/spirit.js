// The spirit page (S-A to S-C): applies the view's classes, mounts the bubble, and reports the
// bubble's size and the pixel ratio so Rust can size the transparent window.
import { renderBubble, stageClasses, spiritClasses } from "./spirit_render.js";
import { panelKey } from "./render.js";
import { mount, applyAppearance } from "./mount.js";
import { setStrings, applyLabels, language } from "./strings.js";
import { getView, act, onView, getStrings } from "./bridge.js";

const stage = document.getElementById("stage");
const spirit = document.getElementById("spirit");
const bubble = document.getElementById("bubble");
const status = document.getElementById("status");
let lastSize = "";

async function loadStrings() {
  const s = await getStrings();
  setStrings(s.language, s.strings);
  applyLabels(document);
}

function fail(e) {
  status.textContent = String(e);
}

function send(a) {
  act(a).then(show, fail);
}

function onAction(a) {
  // the spirit stays at its anchor (owner decision D4): no drag
  if (a.action === "drag_start") return;
  send(a);
}

/** The collapsed bubble's size in CSS pixels (0 × 0 without one) and the pixel ratio. */
function report(expanded) {
  const scale = window.devicePixelRatio || 1;
  const open = !bubble.hidden && !expanded;
  const w = open ? bubble.offsetWidth : 0;
  const h = open ? bubble.offsetHeight : 0;
  const key = `${w}x${h}@${scale}`;
  if (key === lastSize || (open && (w === 0 || h === 0))) return;
  lastSize = key;
  act({ action: "spirit_size", w, h, scale }).catch(fail);
}

async function show(view) {
  if (view.language && view.language !== language()) await loadStrings();
  applyAppearance(document.documentElement, view.appearance);
  const sp = view.spirit || {};
  stage.className = stageClasses(sp);
  spirit.className = spiritClasses(sp);
  const d = renderBubble(view);
  if (!d) {
    bubble.hidden = true;
    bubble.className = "bubble";
    bubble.replaceChildren();
  } else {
    bubble.hidden = false;
    bubble.className = sp.expanded ? "bubble expanded" : "bubble";
    mount(document, bubble, d, onAction);
  }
  report(!!sp.expanded);
}

document.addEventListener("keydown", (ev) => {
  if (ev.target && ev.target.tagName === "INPUT" && ev.key !== "Enter" && ev.key !== "Escape") return;
  const a = panelKey(ev.key);
  if (a) {
    ev.preventDefault();
    send(a);
  }
});

loadStrings()
  .then(getView)
  .then(show, fail);
onView((v) => show(v));
