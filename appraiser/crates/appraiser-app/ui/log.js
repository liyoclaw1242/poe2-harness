// The log window (LG3): a category filter, a text filter, and a read-only text area. The log's
// lines stay English (F1-8); the window's own labels follow the interface language.
import { renderLog } from "./render.js";
import { mount } from "./mount.js";
import { setStrings, applyLabels } from "./strings.js";
import { getLog, getStrings } from "./bridge.js";

const root = document.getElementById("root");
const category = document.getElementById("category");
const filter = document.getElementById("filter");
const status = document.getElementById("status");

function load() {
  const c = category.value === "" ? null : category.value;
  getLog({ category: c, text: filter.value.slice(0, 200) }).then(
    (r) => mount(document, root, renderLog(r.lines), () => {}),
    (e) => (status.textContent = String(e)),
  );
}

getStrings().then((s) => {
  setStrings(s.language, s.strings);
  applyLabels(document);
});
category.addEventListener("change", load);
filter.addEventListener("input", load);
document.getElementById("reload").addEventListener("click", load);
load();
