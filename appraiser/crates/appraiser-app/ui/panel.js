// The panel page.
import { render, panelKey } from "./render.js";
import { mount, applyAppearance } from "./mount.js";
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
  mount(document, root, render(view), onAction);
}

function fail(e) {
  status.textContent = String(e);
}

function send(a) {
  act(a).then(show, fail);
}

function onAction(a) {
  if (a.action === "drag_start") {
    drag = { x: a.x - window.screenX, y: a.y - window.screenY };
    return;
  }
  send(a);
}

document.addEventListener("mousemove", (ev) => {
  if (!drag) return;
  const ratio = window.devicePixelRatio || 1;
  send({ action: "drag_to", x: (ev.screenX - drag.x) * ratio, y: (ev.screenY - drag.y) * ratio });
});
document.addEventListener("mouseup", () => (drag = null));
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
void last;
