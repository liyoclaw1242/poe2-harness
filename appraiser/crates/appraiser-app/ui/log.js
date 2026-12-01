// The log window (LG3): a category filter, a text filter, and a read-only text area.
import { renderLog } from "./render.js";
import { mount } from "./mount.js";
import { getLog } from "./bridge.js";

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

category.addEventListener("change", load);
filter.addEventListener("input", load);
document.getElementById("reload").addEventListener("click", load);
load();
