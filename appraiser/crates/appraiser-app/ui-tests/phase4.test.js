// Phase 4 front end: settings form (RB), chord capture (RB3), typing (FT4), menu (FM5),
// appearance (RA2), and hostile strings in leagues, notes and log lines (UI4x-2).
import { test } from "node:test";
import assert from "node:assert/strict";
import { render, renderMenu, renderLog, renderSettings, menuKey, panelKey, formPatch } from "../ui/render.js";
import { mount, applyAppearance } from "../ui/mount.js";
import { chordFromEvent, KEY_TABLE } from "../ui/keys.js";
import { FakeDocument } from "./fake_dom.js";
import { setStrings } from "../ui/strings.js";
import { readFileSync } from "node:fs";
// F1 (deliberate update): labels come from the Rust tables; these tests read the English one
setStrings("en", JSON.parse(readFileSync(new URL("../i18n/en.json", import.meta.url), "utf8")));

const HOSTILE = "<img src=x onerror=alert(1)>";

function walk(node, out = []) {
  out.push(node);
  for (const c of node.children || []) walk(c, out);
  return out;
}

const view = {
  open: true,
  header: "Gloom Loop",
  realm: "intl",
  language: "en",
  rows: [{ index: 1, checked: true, text: "+52 to maximum Life", min: 46, max: null, step: 1, tier: null }],
  pseudo: [],
  absorbed: [],
  unmatched: [],
  prices: [],
  notes: [HOSTILE],
  locked: false,
  focused: true,
};

test("RB: a changed field gives a patch with only that field", () => {
  const original = { tolerance: 10, theme: "dark", pseudo: true, leagues: { intl: "A" } };
  assert.deepEqual(formPatch(original, { ...original, tolerance: 25 }), { tolerance: 25 });
  assert.deepEqual(formPatch(original, { ...original }), {});
  assert.deepEqual(formPatch(original, { ...original, leagues: { intl: "B" } }), { leagues: { intl: "B" } });
});

test("RB3: key events to chords through the shared table", () => {
  const ev = (code, m = {}) => ({ code, ctrlKey: !!m.ctrl, altKey: !!m.alt, shiftKey: !!m.shift });
  assert.equal(chordFromEvent(ev("KeyD", { ctrl: true, alt: true })), "Ctrl+Alt+D");
  assert.equal(chordFromEvent(ev("Space", { shift: true })), "Shift+Space");
  assert.equal(chordFromEvent(ev("F5")), "F5");
  assert.equal(chordFromEvent(ev("ControlLeft", { ctrl: true })), null);
  assert.equal(chordFromEvent(ev("ShiftRight", { shift: true })), null);
  assert.equal(chordFromEvent(ev("IntlBackslash", { ctrl: true })), null);
  assert.equal(KEY_TABLE.KeyA, "A");
});

test("FT4: typed bounds, empty, junk, Enter and Esc", () => {
  const doc = new FakeDocument();
  const root = doc.createElement("div");
  const sent = [];
  mount(doc, root, render(view), (a) => sent.push(a));
  const min = doc.elements.find((e) => e.tagName === "input" && e.attrs.type === "number");
  min.value = "85";
  min.dispatch("change");
  assert.deepEqual(sent.pop(), { action: "set_bound", index: 1, min: 85, max: null });
  min.value = "";
  min.dispatch("change");
  assert.deepEqual(sent.pop(), { action: "set_bound", index: 1, min: null, max: null });
  min.value = "abc";
  min.dispatch("change");
  assert.equal(sent.length, 0);
  assert.deepEqual(panelKey("Enter"), { action: "search" });
  assert.deepEqual(panelKey("Escape"), { action: "close" });
  assert.equal(panelKey("a"), null);
});

test("FM5: menu selection is a pure function", () => {
  assert.deepEqual(menuKey(0, 4, "ArrowDown"), { index: 1 });
  assert.deepEqual(menuKey(3, 4, "ArrowDown"), { index: 0 });
  assert.deepEqual(menuKey(0, 4, "ArrowUp"), { index: 3 });
  assert.deepEqual(menuKey(2, 4, "Enter"), { index: 2, activate: true });
  assert.deepEqual(menuKey(2, 4, "Escape"), { index: 2, close: true });
  assert.deepEqual(menuKey(2, 4, "x"), { index: 2 });
});

test("RA2: appearance goes through setProperty on fixed names only", () => {
  const doc = new FakeDocument();
  const rootEl = doc.createElement("html");
  applyAppearance(rootEl, { accent: "#3a7bd5", font_size: 16 });
  assert.deepEqual(rootEl.style.props, { "--accent": "#3a7bd5", "--font-size": "16px" });
  const r2 = doc.createElement("html");
  applyAppearance(r2, { theme: "sand", accent: "red;}x{", font_size: "16px; color: red" });
  assert.equal(r2.attrs["data-theme"], "sand");
  assert.deepEqual(r2.style.props, {}, "values that are not the validated shape are ignored");
  const r3 = doc.createElement("html");
  applyAppearance(r3, { theme: "neon" });
  assert.equal(r3.attrs["data-theme"], undefined);
});

test("hostile strings in leagues, notes and log lines stay text", () => {
  const menu = { league: HOSTILE, leagues: [HOSTILE, "Standard"], rate: HOSTILE, rate_state: "" };
  const settings = {
    path: "/x/settings.json",
    values: { realm: "intl", leagues: { intl: HOSTILE } },
    leagues_by_realm: { intl: [HOSTILE] },
    restart_fields: ["realm"],
    notes: [HOSTILE],
    themes: ["dark"],
  };
  for (const desc of [render(view), renderMenu(menu, 0), renderLog([HOSTILE, "ok"]), renderSettings(settings)]) {
    const doc = new FakeDocument();
    const root = doc.createElement("div");
    mount(doc, root, desc, () => {});
    assert.ok(doc.textNodes.some((t) => t.includes(HOSTILE)));
    assert.ok(!doc.elements.some((e) => e.tagName === "img"));
  }
});

test("the panel shows pin and return-to-game controls", () => {
  const names = walk(render(view)).filter((n) => n.action).map((n) => n.action.action);
  assert.ok(names.includes("pin"));
  assert.ok(names.includes("focus_game"));
  const locked = walk(render({ ...view, locked: true })).filter((n) => n.action).map((n) => n.action.action);
  assert.ok(!locked.includes("pin"), "a locked panel has no pin control");
});
