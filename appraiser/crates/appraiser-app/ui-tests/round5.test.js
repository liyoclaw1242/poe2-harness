// Round 5 (section (q)) front end: UD rows (one disabled), TL tier lines, WT/WP waystone and
// tablet rows, in the tree render.js builds, in both languages; no raw id in the tree.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { render } from "../ui/render.js";
import { setStrings } from "../ui/strings.js";
import { tables, walkTree, unstated } from "./walk.js";

function files() {
  const dir = process.env.APPRAISER_UI_VIEWS;
  assert.ok(dir, "APPRAISER_UI_VIEWS is set by the Rust test");
  const d = path.join(dir, "r6");
  return fs
    .readdirSync(d)
    .filter((f) => f.startsWith("shown."))
    .sort()
    .map((f) => [f, JSON.parse(fs.readFileSync(path.join(d, f), "utf8"))]);
}
function walks() {
  const d = path.join(process.env.APPRAISER_UI_VIEWS, "r6");
  return Object.fromEntries(
    fs
      .readdirSync(d)
      .filter((f) => f.startsWith("walk."))
      .sort()
      .map((f) => [f, JSON.parse(fs.readFileSync(path.join(d, f), "utf8"))]),
  );
}
const clone = (x) => JSON.parse(JSON.stringify(x));
const texts = (d) => walkTree(d).filter((n) => typeof n.text === "string").map((n) => n.text);

test("T2: the round-5 rows and lines are in the rendered tree, in both languages", () => {
  const all = files();
  assert.equal(all.length, 12);
  const gates = new Set();
  for (const [f, s] of all) {
    setStrings(s.lang, tables[s.lang]);
    const d = render(s.view);
    const tx = texts(d);
    for (const want of s.texts) assert.ok(tx.some((x) => x === want || x.includes(want)), `${f}: "${want}" not rendered\n${tx.join("\n")}`);
    for (const no of s.absent) assert.ok(!tx.some((x) => x.includes(no)), `${f}: "${no}" must not be rendered`);
    const acts = walkTree(d).filter((n) => n.action).map((n) => JSON.stringify(n.action));
    for (const a of s.actions) assert.ok(acts.includes(JSON.stringify(a)), `${f}: control ${JSON.stringify(a)} missing`);
    for (const g of s.gate.split(" ")) gates.add(g);
  }
  for (const g of ["UD2", "UD3", "TL1", "WT3", "WT4", "WP2", "WP3"]) assert.ok(gates.has(g), `no rendered check for ${g}`);
});

test("UD3: a disabled row has no control that could send it; WP3: unbound lines are text only", () => {
  for (const [f, s] of files()) {
    setStrings(s.lang, tables[s.lang]);
    const d = render(s.view);
    if (s.name === "ud3_disabled") {
      const acts = walkTree(d).filter((n) => n.action && n.action.action === "set_filter").map((n) => n.action.name);
      assert.ok(!acts.some((n) => n.startsWith("unrevealed_")), `${f}: ${acts}`);
      assert.ok(!walkTree(d).some((n) => n.filterBound && n.filterBound.startsWith("unrevealed_")), `${f}: a bound input`);
    }
    if (s.name === "wt_waystone_all_rows") {
      const unbound = walkTree(d).find((n) => n.cls === "unbound");
      assert.ok(unbound, `${f}: the unbound block`);
      assert.ok(!walkTree(unbound).some((n) => n.action || n.filterBound), `${f}: an unbound line has a control`);
    }
  }
});

test("no raw id in the round-5 rows (the item-filters block and the search options)", () => {
  for (const [f, s] of files()) {
    setStrings(s.lang, tables[s.lang]);
    const blocks = walkTree(render(s.view)).filter((n) => n.cls === "item-filters" || n.cls === "search-options");
    const tx = blocks.flatMap((b) => texts(b)).join("\n");
    assert.ok(!/pseudo\.pseudo_|\bmap_(tier|packsize|iir|bonus|revives|gold|experience|magic_monsters|rare_monsters)\b|map\.waystone|map\.tablet/.test(tx.replace(/"[^"]*"/g, "")), `${f}: a raw id is rendered\n${tx}`);
  }
});

test("T3: every leaf of every round-5 request is stated in the rendered tree, in both languages", () => {
  const all = walks();
  assert.equal(Object.keys(all).length, 10);
  for (const [f, w] of Object.entries(all)) {
    const leaf = unstated(w.lang, w.view, w.body, null);
    assert.equal(leaf, null, `${f}: ${leaf}`);
  }
  for (const lang of ["en", "zh-TW"]) {
    const every = all[`walk.waystone_every_row.${lang}.json`];
    const mf = Object.keys(every.body.query.filters.map_filters.filters).sort();
    assert.deepEqual(mf, ["map_bonus", "map_experience", "map_gold", "map_iir", "map_magic_monsters", "map_packsize", "map_rare_monsters", "map_revives", "map_tier"]);
    const s = JSON.stringify(all[`walk.rare_both_unrevealed.${lang}.json`].body);
    assert.ok(s.includes("unrevealed_prefix_mods") && s.includes("unrevealed_suffix_mods"), s);
    assert.ok(JSON.stringify(all[`walk.tablet_uses.${lang}.json`].body).includes('"pseudo.pseudo_number_of_uses_remaining","value":{"min":4}'));
    // WP3: the unbound line is in the tree as text, and in no request
    const d = all[`walk.waystone_unbound_defaults.${lang}.json`];
    setStrings(lang, tables[lang]);
    assert.ok(texts(render(d.view)).includes("Item Quantity: +32% (augmented)"));
    for (const w of Object.values(all)) assert.ok(!/quantity/i.test(JSON.stringify(w.body)), "an unbound line reached a request");
  }
});

test("T3 tamper: a hidden round-5 leaf fails the walk", () => {
  const all = walks();
  for (const lang of ["en", "zh-TW"]) {
    // a map filter the user did not tick
    const def = all[`walk.waystone_unbound_defaults.${lang}.json`];
    const b1 = clone(def.body);
    b1.query.filters.map_filters.filters.map_gold = { min: 10 };
    assert.match(unstated(lang, def.view, b1, null) || "", /map_gold/);
    // a ticked map row removed from the tree
    const every = all[`walk.waystone_every_row.${lang}.json`];
    const v2 = clone(every.view);
    v2.search.filters.map_props = v2.search.filters.map_props.filter((r) => r.name !== "map_iir");
    assert.match(unstated(lang, v2, every.body, null) || "", /map_iir/);
    // a changed minimum
    const b3 = clone(every.body);
    b3.query.filters.map_filters.filters.map_bonus.min = 1;
    assert.match(unstated(lang, every.view, b3, null) || "", /map_bonus/);
    // the tier with its row unticked
    const v4 = clone(every.view);
    v4.search.filters.map_tier.on = false;
    assert.match(unstated(lang, v4, every.body, null) || "", /map_tier/);
    // an unrevealed stat sent while its row is off
    const un = all[`walk.rare_both_unrevealed.${lang}.json`];
    const v5 = clone(un.view);
    v5.search.filters.unrevealed = v5.search.filters.unrevealed.map((r) => (r.name === "unrevealed_suffix" ? { ...r, on: false } : r));
    assert.match(unstated(lang, v5, un.body, null) || "", /stats/);
    // a disabled row cannot state a leaf
    const v6 = clone(un.view);
    v6.search.filters.unrevealed = v6.search.filters.unrevealed.map((r) => ({ ...r, disabled: "x" }));
    assert.match(unstated(lang, v6, un.body, null) || "", /stats/);
    // the uses minimum changed in the body
    const tab = all[`walk.tablet_uses.${lang}.json`];
    const b7 = clone(tab.body);
    const f = b7.query.stats[0].filters.find((x) => x.id === "pseudo.pseudo_number_of_uses_remaining");
    f.value.min = 9;
    assert.match(unstated(lang, tab.view, b7, null) || "", /stats/);
  }
});

test("nits: the tier is stated once; one row per filter shows every line it came from", () => {
  const all = walks();
  for (const lang of ["en", "zh-TW"]) {
    const w = all[`walk.waystone_every_row.${lang}.json`];
    setStrings(lang, tables[lang]);
    const tx = texts(render(w.view));
    const tierLine = tables[lang]["search.map_tier"].split("{range}")[0];
    assert.ok(!tx.some((x) => x.startsWith(tierLine) && x !== tables[lang]["filter.map_tier"]), `${lang}: the tier line repeats the row`);
    const rows = w.view.search.filters.map_props.map((r) => r.name);
    assert.equal(new Set(rows).size, rows.length, `${lang}: one row per filter`);
    const rare = w.view.search.filters.map_props.find((r) => r.name === "map_rare_monsters");
    assert.deepEqual(rare.copied, ["Monster Rarity: +20% (augmented)", "Rare Monsters: +20% (augmented)"]);
    for (const c of rare.copied) assert.ok(tx.includes(c), `${lang}: "${c}" shown under its row`);
  }
});
