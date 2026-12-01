// The floating menu (FM).
import { renderMenu, menuKey, MENU_ENTRIES } from "./render.js";
import { mount, applyAppearance } from "./mount.js";
import { setStrings, applyLabels, language } from "./strings.js";
import { getView, menuAction, onView, getStrings } from "./bridge.js";

const root = document.getElementById("root");
const status = document.getElementById("status");
let selected = 0;
let view = null;

async function loadStrings() {
  const s = await getStrings();
  setStrings(s.language, s.strings);
  applyLabels(document);
}

async function show(v) {
  view = v;
  if (v.language && v.language !== language()) await loadStrings();
  applyAppearance(document.documentElement, v.appearance);
  mount(document, root, renderMenu(v.menu, selected), onAction);
}

function send(a) {
  menuAction(a).then(show, (e) => (status.textContent = String(e)));
}

function onAction(a) {
  if (a.action === "field" && a.name === "league") send({ action: "set_league", league: a.value });
  else if (a.action === "field" && a.name === "ui_language") send({ action: "set_ui_language", language: a.value });
  else if (a.action !== "field") send(a);
}

document.addEventListener("keydown", (ev) => {
  if (ev.target && ev.target.tagName === "SELECT" && ev.key !== "Escape") return;
  const r = menuKey(selected, MENU_ENTRIES.length, ev.key);
  selected = r.index;
  if (r.close) send({ action: "close" });
  else if (r.activate) {
    // UL4: Update the lists names the current realm, as the button does
    const action = MENU_ENTRIES[selected][1];
    send(action === "refresh_data" ? { action, realm: (view && view.menu && view.menu.realm) || "intl" } : { action });
  }
  else if (view) show(view);
});
window.addEventListener("blur", () => send({ action: "close" }));

loadStrings()
  .then(getView)
  .then(show, (e) => (status.textContent = String(e)));
onView(show);
