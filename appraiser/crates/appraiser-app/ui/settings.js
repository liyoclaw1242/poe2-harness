// The settings window and the localhost settings page (the same file; bridge.js is the Tauri
// bridge in the app and the fetch bridge on the localhost page).
import { renderSettings, formPatch } from "./render.js";
import { mount, applyAppearance } from "./mount.js";
import { chordFromEvent } from "./keys.js";
import { setStrings, applyLabels, S } from "./strings.js";
import { getSettings, setSettings, refreshLeagues, localhost, getStrings, setBackground, isWeb } from "./bridge.js";

const root = document.getElementById("root");
let current = null;
let edited = null;
let message = "";
let capturing = null;

async function loadStrings() {
  const s = await getStrings();
  setStrings(s.language, s.strings);
  applyLabels(document);
}

function draw() {
  if (!current) return;
  applyAppearance(document.documentElement, { theme: edited.theme, accent: edited.accent, font_size: edited.font_size });
  mount(document, root, renderSettings(current, edited, message, { web: isWeb }), onAction);
}

function adopt(s) {
  current = s;
  edited = JSON.parse(JSON.stringify(s.values));
  draw();
}

function load() {
  getSettings().then(adopt, fail);
}

function fail(e) {
  if (e && e.errors) message = e.errors.map((f) => `${f.field}: ${f.message}`).join("; ");
  else message = String(e);
  draw();
}

function say(key) {
  message = S(key);
  draw();
}

function onAction(a) {
  if (a.action === "field") {
    if (a.name === "league") edited.leagues = { ...(edited.leagues || {}), [edited.realm || "intl"]: a.value };
    else edited[a.name] = a.value;
    draw();
  } else if (a.action === "capture") {
    capturing = a.field;
    say("settings.capture_hint");
  } else if (a.action === "save") {
    const before = current.language;
    setSettings(formPatch(current.values, edited)).then(async (s) => {
      if (s.language !== before) await loadStrings();
      adopt(s);
      say(s.restart && s.restart.length ? "settings.saved_restart" : "settings.saved");
    }, fail);
  } else if (a.action === "refresh_leagues") {
    refreshLeagues().then(() => setTimeout(load, 1500), fail);
  } else if (a.action === "localhost_start") {
    localhost("start").then((r) => say(r.running ? "settings.page_open" : "settings.page_not_started"), fail);
  } else if (a.action === "localhost_stop") {
    localhost("stop").then(() => say("settings.page_stopped"), fail);
  } else if (a.action === "upload_background") {
    setBackground({ action: "set", data_b64: a.data_b64 }).then((s) => {
      adopt(s);
      say("settings.background_set");
    }, fail);
  } else if (a.action === "remove_background") {
    setBackground({ action: "remove" }).then((s) => {
      adopt(s);
      say("settings.background_removed");
    }, fail);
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
  message = S("settings.recorded").replace("{chord}", chord);
  draw();
});

loadStrings().then(load, fail);
