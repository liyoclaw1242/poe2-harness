// Item compare, phase 3b (docs/research/2026-12-04-appraiser-compare-phase3b.md) front end, J5:
// flask and charm rows ("Activating this flask"), jewel socket labels (PoB's numbers, never the
// node id), "no change in the values shown", a full charm limit, item sockets with the other
// weapon set's sockets skipped, and the "no allocated socket" line, in both languages; text nodes
// only; no raw Lua string in zh-TW; no verdict word.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { render } from "../ui/render.js";
import { setStrings } from "../ui/strings.js";
import { tables, walkTree } from "./walk.js";

function dir() {
  const d = process.env.APPRAISER_UI_VIEWS;
  assert.ok(d, "APPRAISER_UI_VIEWS is set by the Rust test");
  return path.join(d, "cp");
}
const NAMES = ["flask", "charm", "jewel", "charm_zero", "weapon_socket", "charm_full", "item_sockets", "no_socket", "jewel_five"];
const LANGS = ["en", "zh-TW"];
const view = (lang, name) => JSON.parse(fs.readFileSync(path.join(dir(), `p3b.${lang}.${name}.json`), "utf8"));
const texts = (d) => walkTree(d).filter((n) => typeof n.text === "string").map((n) => n.text);
const section = (v) => walkTree(render(v)).find((n) => n.cls === "compare");
const fill = (s, params) => Object.entries(params).reduce((x, [k, v]) => x.replace(`{${k}}`, v), s);

test("J5: every phase 3b view renders its rows as Rust gave them, in both languages", () => {
  for (const lang of LANGS) {
    setStrings(lang, tables[lang]);
    const t = tables[lang];
    for (const name of NAMES) {
      const s = view(lang, name);
      const sec = section(s.view);
      assert.ok(sec, `${lang} ${name}: a compare section`);
      const rows = walkTree(sec).filter((n) => n.cls === "cmp-row");
      assert.equal(rows.length, s.view.compare.rows.length, `${lang} ${name}`);
      for (const [i, r] of rows.entries()) {
        const want = s.view.compare.rows[i];
        assert.deepEqual(texts(r), [want.slot, ...want.lines], `${lang} ${name}: row ${i}`);
      }
      const skips = walkTree(sec).filter((n) => n.cls === "cmp-skip").map((n) => texts(n)[0]);
      assert.deepEqual(skips, s.view.compare.skipped, `${lang} ${name}: skipped`);
    }
    // the flask: its header, the no-change line; the charm: its header and the equipped charms
    const flask = view(lang, "flask").view.compare.rows;
    assert.equal(flask.length, 1);
    assert.equal(flask[0].slot, fill(t["cmp.toggle_flask"], { slot: t["cmp.slot.flask1"] }));
    assert.ok(flask[0].lines.includes(t["cmp.no_change"]), `${lang}: no change`);
    const charm = view(lang, "charm").view.compare.rows;
    assert.equal(charm[0].slot, t["cmp.toggle_charm"]);
    assert.ok(!charm[0].lines.includes(t["cmp.no_change"]), `${lang}: the charm changes EHP`);
    assert.ok(charm[0].lines.includes(fill(t["cmp.equipped_inactive"], { slot: t["cmp.slot.charm1"], name: "Sapphire Charm" })));
    const full = view(lang, "charm_full").view.compare.rows[0].lines;
    assert.ok(full.includes(t["cmp.charms_full"]), `${lang}: the full limit`);
    assert.ok(!view(lang, "charm_zero").view.compare.rows[0].lines.includes(t["cmp.charms_full"]), `${lang}: limit 0`);
    const w = view(lang, "weapon_socket").view.compare.rows[0].lines;
    assert.ok(w.includes(fill(t["cmp.offhand_jewel"], { slot: t["cmp.slot.weapon2"], name: "S, Splintered Tower Shield" })), `${lang}: off-hand`);
    assert.ok(full.includes(fill(t["cmp.already_active"], { slot: t["cmp.slot.charm2"] })), `${lang}: already active`);
    // jewels: PoB's socket numbers and item sockets through the closed table
    const jewel = view(lang, "jewel").view.compare.rows.map((r) => r.slot);
    assert.deepEqual(jewel, [
      fill(t["cmp.socket_tree"], { n: "1", equipped: "Carrion Spark, Ruby" }),
      fill(t["cmp.socket_tree"], { n: "2", equipped: "Brood Ember, Ruby" }),
      fill(t["cmp.socket_tree"], { n: "3", equipped: "Split Personality, Ruby" }),
    ]);
    const items = view(lang, "item_sockets").view.compare;
    assert.deepEqual(items.rows.map((r) => r.slot), [
      fill(t["cmp.socket_item"], { slot: t["cmp.slot.helmet"], n: "1", equipped: t["cmp.empty"] }),
      fill(t["cmp.socket_item"], { slot: t["cmp.slot.helmet"], n: "2", equipped: t["cmp.empty"] }),
      fill(t["cmp.slot"], { slot: t["cmp.slot.other"], equipped: t["cmp.empty"] }),
    ]);
    assert.deepEqual(items.skipped, [
      fill(t["cmp.skip_other_set_socket"], { slot: t["cmp.slot.weapon1_swap"], n: "1" }),
      fill(t["cmp.skip_other_set"], { slot: t["cmp.slot.other"] }),
    ]);
    assert.deepEqual(view(lang, "no_socket").view.compare.skipped, [t["cmp.skip_no_socket"]]);
    assert.equal(view(lang, "jewel_five").view.compare.rows.length, 5);
  }
});

test("J5: the phase 3b views are text nodes only", () => {
  for (const lang of LANGS) {
    setStrings(lang, tables[lang]);
    for (const name of NAMES) {
      for (const n of walkTree(section(view(lang, name).view))) {
        for (const k of Object.keys(n)) assert.ok(["tag", "cls", "children", "text"].includes(k), `${lang} ${name}: ${k}`);
      }
    }
  }
});

test("J5: no raw Lua string, key or node id in the zh-TW phase 3b views", () => {
  const raw = ["activate", "Activating", "Jewel socket", "socket", "Socket", "no allocated", "other weapon set",
    "already", "charm slots", "No change", "Equipped in", "Flask 1", "Charm 1", "Helmet", "Another", "Weapon 2", "two-handed", "7960", "cmp."];
  setStrings("zh-TW", tables["zh-TW"]);
  for (const name of NAMES) {
    const tx = texts(section(view("zh-TW", name).view)).join("\n");
    for (const r of raw) assert.ok(!tx.includes(r), `${name}: "${r}" in\n${tx}`);
  }
});

const VERDICT = { en: ["better", "upgrade", "recommended", "worse"], "zh-TW": ["更好", "升級", "推薦", "較差"] };

test("J5: no verdict word in the phase 3b views", () => {
  for (const lang of LANGS) {
    setStrings(lang, tables[lang]);
    for (const name of NAMES) {
      const tx = texts(section(view(lang, name).view)).join("\n").toLowerCase();
      for (const words of Object.values(VERDICT)) for (const w of words) assert.ok(!tx.includes(w), `${lang} ${name}: ${w}`);
    }
  }
});
