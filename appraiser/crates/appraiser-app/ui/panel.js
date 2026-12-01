// The panel page.
import { render, panelKey } from "./render.js";
import { mount, applyAppearance } from "./mount.js";
import { getView, act, onView } from "./bridge.js";

const root = document.getElementById("root");
const status = document.getElementById("status");
let drag = null;

function show(view) {
  applyAppearance(document.documentElement, view.appearance);
  mount(document, root, render(view), onAction);
}

function send(a) {
  act(a).then(show, (e) => (status.textContent = String(e)));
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

getView().then(show, (e) => (status.textContent = String(e)));
onView(show);
