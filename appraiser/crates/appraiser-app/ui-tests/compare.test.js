// Item compare, phase 2 (docs/research/2026-12-03-appraiser-compare-ui.md) front end: the compare
// section in the tree render.js builds, in both languages, for every state (calculating, rows,
// each failure line); text nodes only; no raw Lua string in the zh-TW panel; no verdict word in
// either table or in any rendered compare output; the settings window's build line and "Remove
// build" (the app only, never the localhost page).
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { render, renderSettings } from "../ui/render.js";
import { setStrings } from "../ui/strings.js";
import { fileURLToPath } from "node:url";
import { tables, walkTree } from "./walk.js";

// the two-hand compare's skipped slots, from the committed harness reference (PoB 1.0: one per
// other weapon set)
const here = path.dirname(fileURLToPath(import.meta.url));
const TWO_HAND_SKIPPED = JSON.parse(
  fs.readFileSync(path.join(here, "../../../../harness/tests/data/engine_reference.json"), "utf8"),
).calls[4].result.skipped;

function dir() {
  const d = process.env.APPRAISER_UI_VIEWS;
  assert.ok(d, "APPRAISER_UI_VIEWS is set by the Rust test");
  return path.join(d, "cp");
}
function files(prefix) {
  return fs
    .readdirSync(dir())
    .filter((f) => f.startsWith(prefix))
    .sort()
    .map((f) => [f, JSON.parse(fs.readFileSync(path.join(dir(), f), "utf8"))]);
}
const texts = (d) => walkTree(d).filter((n) => typeof n.text === "string").map((n) => n.text);
function section(view) {
  return walkTree(render(view)).find((n) => n.cls === "compare");
}

const LINE_KEYS = {
  calculating: "cmp.calculating",
  failed: "cmp.failed",
  zh: "cmp.zh",
  unparsed: "cmp.unparsed",
  unavailable: "build.unavailable",
  build_unreadable: "build.unreadable_saved",
};

test("CP8: the compare section renders in both languages, in every state", () => {
  const all = files("shown.");
  const seen = new Set();
  for (const [f, s] of all) {
    setStrings(s.lang, tables[s.lang]);
    const sec = section(s.view);
    assert.ok(sec, `${f}: no compare section`);
    const tx = texts(sec);
    assert.equal(tx[0], tables[s.lang]["cmp.title"], `${f}: the title first`);
    if (s.view.compare.build) assert.ok(tx.includes(s.view.compare.build), `${f}: the build line`);
    // review item 8: the build line is shown once
    assert.equal(tx.filter((x) => x === s.view.compare.line && x === s.view.compare.build).length, 0, `${f}: the build line twice`);
    if (LINE_KEYS[s.name]) {
      assert.ok(tx.includes(tables[s.lang][LINE_KEYS[s.name]]), `${f}: its one line\n${tx.join("\n")}`);
      assert.equal(walkTree(sec).filter((n) => n.cls && n.cls.startsWith("cmp-row")).length, 0, `${f}: no row`);
    }
    if (s.name.startsWith("rows")) {
      const rows = walkTree(sec).filter((n) => n.cls === "cmp-row");
      assert.equal(rows.length, s.view.compare.rows.length, f);
      assert.ok(rows.length >= 1, f);
      for (const [i, r] of rows.entries()) {
        const want = s.view.compare.rows[i];
        assert.deepEqual(texts(r), [want.slot, ...want.lines], `${f}: row ${i}`);
      }
    }
    if (s.name === "rows_two_hand") {
      // the off-hand note and the other weapon set
      assert.ok(tx.some((x) => x.includes("Threaded Light, Woven Focus")), `${f}: the off-hand`);
      const skips = walkTree(sec).filter((n) => n.cls === "cmp-skip");
      assert.equal(skips.length, TWO_HAND_SKIPPED.length, `${f}: one line per skipped slot`);
      assert.ok(TWO_HAND_SKIPPED.length >= 1, `${f}: the other weapon set`);
      // every skipped weapon slot is named (set 3 too), never "another slot"
      const other = tables[s.lang]["cmp.slot.other"];
      assert.ok(!texts(sec).some((x) => x.includes(other)), `${f}: a skipped slot without a name`);
    }
    if (s.name === "slot_error") {
      const err = walkTree(sec).filter((n) => n.cls === "cmp-row error");
      assert.equal(err.length, 1, f);
      assert.ok(texts(err[0]).includes(tables[s.lang]["cmp.slot_error"]), f);
      assert.ok(tx.includes(tables[s.lang]["cmp.skip_other"]), `${f}: an unknown reason is one generic line`);
      assert.ok(tx.some((x) => x.includes(tables[s.lang]["cmp.na"])), `${f}: a null multiple is n/a`);
      assert.ok(tx.some((x) => x.includes("×1.25")), `${f}: a Full DPS ratio`);
      assert.ok(walkTree(sec).some((n) => n.cls === "cmp-line unparsed-lines"), `${f}: the unread lines`);
    }
    seen.add(`${s.name} ${s.lang}`);
  }
  for (const lang of ["en", "zh-TW"]) {
    for (const n of ["calculating", "rows_ring", "rows_two_hand", "failed", "unparsed", "zh", "unavailable", "build_unreadable", "slot_error"]) {
      assert.ok(seen.has(`${n} ${lang}`), `no rendered ${n} in ${lang}`);
    }
  }
});

test("UI3: the compare section is text nodes only, no control but none", () => {
  for (const [f, s] of files("shown.")) {
    setStrings(s.lang, tables[s.lang]);
    for (const n of walkTree(section(s.view))) {
      for (const k of Object.keys(n)) assert.ok(["tag", "cls", "children", "text"].includes(k), `${f}: ${k} on a node`);
      if (n.text !== undefined) assert.equal(typeof n.text, "string", f);
    }
  }
});

test("edit 9: no raw Lua string or key in the zh-TW compare section", () => {
  const raw = [
    "other weapon set",
    "no valid slot",
    "not counted",
    "CalcSetup",
    "attempt to",
    "Weapon 1",
    "Ring 1",
    "Ring 2",
    "Flasks",
    "Fire",
    "Chaos",
    "Strength",
    "Level",
    "n/a",
    "cmp.",
    "build.",
  ];
  for (const [f, s] of files("shown.")) {
    if (s.lang !== "zh-TW") continue;
    setStrings(s.lang, tables[s.lang]);
    const tx = texts(section(s.view)).join("\n");
    for (const r of raw) assert.ok(!tx.includes(r), `${f}: "${r}" in\n${tx}`);
  }
});

const VERDICT = { en: ["better", "upgrade", "recommended", "worse"], "zh-TW": ["更好", "升級", "推薦", "較差"] };

test("new gate: no verdict word in either table or in the rendered compare output", () => {
  for (const [lang, words] of Object.entries(VERDICT)) {
    for (const table of Object.values(tables)) {
      for (const [k, v] of Object.entries(table)) {
        for (const w of words) assert.ok(!v.toLowerCase().includes(w), `${k}: "${w}" in "${v}"`);
      }
    }
    for (const [f, s] of files("shown.")) {
      setStrings(s.lang, tables[s.lang]);
      const tx = texts(section(s.view)).join("\n").toLowerCase();
      for (const w of words) assert.ok(!tx.includes(w), `${f}: "${w}" rendered (${lang} list)`);
    }
  }
});

test("edit 8: the settings window shows the build line; Remove build in the app only; never the code", () => {
  const all = files("settings.");
  assert.equal(all.length, 2);
  for (const [f, s] of all) {
    setStrings(s.lang, tables[s.lang]);
    assert.ok(!JSON.stringify(s.settings).includes(s.code_head), `${f}: the code in the settings view`);
    const app = walkTree(renderSettings(s.settings, null, "", { web: false }));
    assert.ok(app.some((n) => n.text === s.settings.build.line), `${f}: the build line`);
    assert.ok(app.some((n) => n.action && n.action.action === "remove_build"), `${f}: Remove build`);
    const web = walkTree(renderSettings(s.settings, null, "", { web: true }));
    assert.ok(!web.some((n) => n.action && n.action.action === "remove_build"), `${f}: Remove build on the localhost page`);
    // no build: the hint, and no button
    const none = walkTree(renderSettings({ ...s.settings, build: null }, null, "", { web: false }));
    assert.ok(none.some((n) => n.text === tables[s.lang]["build.none"]), f);
    assert.ok(!none.some((n) => n.action && n.action.action === "remove_build"), f);
  }
});
