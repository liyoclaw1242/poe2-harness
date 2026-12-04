// The panel page.
import { render, panelKey } from "./render.js";
import { mount, applyAppearance, onPanelKey } from "./mount.js";
import { setStrings, applyLabels, language } from "./strings.js";
import { getView, act, onView, getStrings } from "./bridge.js";

const root = document.getElementById("root");
const status = document.getElementById("status");
let drag = null;
let last = null;

async function loadStrings() {
  const s = await getStrings();
  setStrings(s.language, s.strings);
  applyLabels(document);
}

async function show(view) {
  last = view;
  if (view.language && view.language !== language()) await loadStrings();
  applyAppearance(document.documentElement, view.appearance);
  // a typed value is kept across re-renders of the same item only
  mount(document, root, render(view), onAction, view && view.open ? view.header : null);
}

function fail(e) {
  status.textContent = String(e);
}

function send(a) {
  return act(a).then(show, fail);
}

function onAction(a) {
  if (a.action === "drag_start") {
    drag = { x: a.x - window.screenX, y: a.y - window.screenY };
    return undefined;
  }
  return send(a);
}

document.addEventListener("mousemove", (ev) => {
  if (!drag) return;
  const ratio = window.devicePixelRatio || 1;
  send({ action: "drag_to", x: (ev.screenX - drag.x) * ratio, y: (ev.screenY - drag.y) * ratio });
});
document.addEventListener("mouseup", () => (drag = null));
// Enter in a typed bound commits it before the search (audit)
document.addEventListener("keydown", (ev) => onPanelKey(ev, panelKey, send));

loadStrings()
  .then(getView)
  .then(show, fail);
onView((v) => show(v));
void last;
