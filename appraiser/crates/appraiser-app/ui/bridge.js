// The only file that talks to Rust: five commands and the `view` event (UI6, UI8).
import { render, renderSettings } from "./render.js";
import { mount } from "./mount.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const root = document.getElementById("root");
const page = document.body.dataset.page;

function show(view) {
  mount(document, root, render(view), act);
}

function act(action) {
  invoke("act", { action }).then(show, showError);
}

function showError(e) {
  const status = document.getElementById("status");
  if (status) status.textContent = String(e);
}

if (page === "panel") {
  invoke("get_view").then(show, showError);
  listen("view", (e) => show(e.payload));
} else if (page === "paste") {
  const text = document.getElementById("text");
  document.getElementById("parse").addEventListener("click", () => {
    invoke("paste_parse", { text: text.value }).then(() => showError(""), showError);
  });
} else if (page === "settings") {
  const load = () =>
    invoke("get_settings").then((s) => mount(document, root, renderSettings(s), () => {}), showError);
  document.getElementById("refresh").addEventListener("click", () => {
    invoke("refresh_leagues").then(() => setTimeout(load, 1500), showError);
  });
  load();
}
