// The settings window and the localhost settings page (the same file; bridge.js is the Tauri
// bridge in the app and the fetch bridge on the localhost page).
import { renderSettings, formPatch } from "./render.js";
import { mount, applyAppearance } from "./mount.js";
import { chordFromEvent } from "./keys.js";
import { getSettings, setSettings, refreshLeagues, localhost } from "./bridge.js";

const root = document.getElementById("root");
let current = null;
let edited = null;
let message = "";
let capturing = null;

function draw() {
  if (!current) return;
  applyAppearance(document.documentElement, {
    theme: edited.theme,
    accent: edited.accent,
    font_size: edited.font_size,
  });
  mount(document, root, renderSettings(current, edited, message), onAction);
}

function load() {
  getSettings().then((s) => {
    current = s;
    edited = JSON.parse(JSON.stringify(s.values));
    draw();
  }, fail);
}

function fail(e) {
  if (e && e.errors) message = e.errors.map((f) => `${f.field}: ${f.message}`).join("; ");
  else message = String(e);
  draw();
}

function onAction(a) {
  if (a.action === "field") {
    if (a.name === "league") edited.leagues = { ...(edited.leagues || {}), [edited.realm || "intl"]: a.value };
    else edited[a.name] = a.value;
    draw();
  } else if (a.action === "capture") {
    capturing = a.field;
    message = "Press the keys for the hotkey (Esc cancels).";
    draw();
  } else if (a.action === "save") {
    const patch = formPatch(current.values, edited);
    setSettings(patch).then((s) => {
      current = s;
      edited = JSON.parse(JSON.stringify(s.values));
      message = s.restart && s.restart.length ? `Saved; after a restart: ${s.restart.join(", ")}` : "Saved.";
      draw();
    }, fail);
  } else if (a.action === "refresh_leagues") {
    refreshLeagues().then(() => setTimeout(load, 1500), fail);
  } else if (a.action === "localhost_start") {
    localhost("start").then((r) => fail(r.running ? "The settings page is open in your browser." : "Not started."), fail);
  } else if (a.action === "localhost_stop") {
    localhost("stop").then(() => fail("The settings page is stopped."), fail);
  }
}

document.addEventListener("keydown", (ev) => {
  if (!capturing) return;
  ev.preventDefault();
  if (ev.key === "Escape") {
    capturing = null;
    message = "";
    draw();
    return;
  }
  const chord = chordFromEvent(ev);
  if (!chord) return;
  edited[capturing] = chord;
  capturing = null;
  message = `Recorded ${chord}; press Save to apply.`;
  draw();
});

load();
