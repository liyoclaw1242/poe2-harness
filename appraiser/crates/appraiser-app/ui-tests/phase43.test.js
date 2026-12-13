// Phase 4.3 (section (p)) front end: A5, U3–U5, C2, S1–S3 in the tree render.js builds, in both
// languages; the matched id is never shown; Search sits in the top bar (S2).
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { render, renderSettings } from "../ui/render.js";
import { setStrings } from "../ui/strings.js";
import { tables, walkTree } from "./walk.js";

function files() {
  const dir = process.env.APPRAISER_UI_VIEWS;
  assert.ok(dir, "APPRAISER_UI_VIEWS is set by the Rust test");
  const d = path.join(dir, "r5");
  return fs.readdirSync(d).sort().map((f) => [f, JSON.parse(fs.readFileSync(path.join(d, f), "utf8"))]);
}
const texts = (d) => walkTree(d).filter((n) => typeof n.text === "string").map((n) => n.text);

test("T2: the phase-4.3 states, lines and controls are in the rendered tree, in both languages", () => {
  const all = files();
  assert.equal(all.length, 22);
  const gates = new Set();
  for (const [f, s] of all) {
    setStrings(s.lang, tables[s.lang]);
    const d = s.kind === "settings" ? renderSettings(s.view) : render(s.view);
    const tx = texts(d);
    for (const want of s.texts) assert.ok(tx.some((x) => x === want || x.includes(want)), `${f}: "${want}" not rendered\n${tx.join("\n")}`);
    const acts = walkTree(d).filter((n) => n.action).map((n) => JSON.stringify(n.action));
    for (const a of s.actions) assert.ok(acts.includes(JSON.stringify(a)), `${f}: control ${JSON.stringify(a)} missing`);
    for (const g of s.gate.split(" ")) gates.add(g);
  }
  for (const g of ["A5", "A6", "U3", "U4", "U5", "Z4", "C2", "S1", "S2", "S3"]) assert.ok(gates.has(g), `no rendered check for ${g}`);
});

test("A5: the matched id is not shown; S2: Search is in the top bar, the primary control", () => {
  for (const [f, s] of files()) {
    if (s.kind !== "panel") continue;
    setStrings(s.lang, tables[s.lang]);
    const d = render(s.view);
    const opts = walkTree(d).filter((n) => n.cls === "search-options").flatMap((n) => texts(n));
    assert.ok(!opts.some((x) => /\bexalted\b/.test(x)), `${f}: an id in the Search options: ${opts}`);
    if (s.name.startsWith("s1_")) {
      const top = walkTree(d).find((n) => n.cls === "top");
      const btn = walkTree(top).find((n) => n.action && n.action.action === "search");
      assert.ok(btn && btn.cls.includes("primary"), `${f}: Search beside the header, primary`);
      // S1: the price area says it too
      assert.ok(walkTree(d).some((n) => n.cls === "price-placeholder"));
    }
  }
});

test("U5: \"none of these: search by its modifiers\" is the last choice in every state, in both languages", () => {
  let seen = 0;
  for (const [f, s] of files()) {
    if (!s.name.startsWith("u")) continue;
    setStrings(s.lang, tables[s.lang]);
    const d = render(s.view);
    const chooses = walkTree(d).filter((n) => n.action && n.action.action === "choose_unique");
    const last = chooses[chooses.length - 1];
    assert.ok(last && last.cls.includes("by-mods"), `${f}: the by-modifiers choice is last`);
    assert.equal(last.action.index, chooses.length - 1, `${f}`);
    assert.ok(texts(last).includes(tables[s.lang]["search.zh_by_mods"]), `${f}: its text`);
    seen += 1;
  }
  assert.equal(seen, 10, "identified, named, offered, none and by choice, in two languages");
});

test("A6: no Search where the item search would name no item; the reason is shown", () => {
  for (const [f, s] of files()) {
    if (!s.name.startsWith("a6_")) continue;
    setStrings(s.lang, tables[s.lang]);
    const d = render(s.view);
    assert.ok(!walkTree(d).some((n) => n.action && (n.action.action === "search" || n.action.action === "search_as")), `${f}: a search control`);
    assert.ok(walkTree(d).some((n) => n.cls && n.cls.includes("search-disabled")), `${f}: the reason`);
  }
});
