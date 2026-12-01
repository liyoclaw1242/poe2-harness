// Loop round 3 (section (n)) front end. T2: the item-filter rows, the item-level explanation, the
// corrupted choice, the sockets hint, listing ages and the summary, in the tree render.js builds,
// in both languages. T3: the walk over every new request leaf, each control alone and all on.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { render } from "../ui/render.js";
import { mount } from "../ui/mount.js";
import { FakeDocument } from "./fake_dom.js";
import { setStrings } from "../ui/strings.js";
import { unstated, tables, walkTree } from "./walk.js";

function files(prefix) {
  const dir = process.env.APPRAISER_UI_VIEWS;
  assert.ok(dir, "APPRAISER_UI_VIEWS is set by the Rust test");
  const d = path.join(dir, "r3");
  return fs
    .readdirSync(d)
    .filter((f) => f.startsWith(prefix))
    .sort()
    .map((f) => [f, JSON.parse(fs.readFileSync(path.join(d, f), "utf8"))]);
}
const texts = (d) => walkTree(d).filter((n) => typeof n.text === "string").map((n) => n.text);

test("T2: every round-3 row, control and line is in the rendered tree, in both languages", () => {
  const all = files("shown.");
  assert.ok(all.length >= 12, `${all.length} flows`);
  const gates = new Set();
  for (const [f, s] of all) {
    setStrings(s.lang, tables[s.lang]);
    const d = render(s.view);
    const tx = texts(d);
    for (const want of s.texts) assert.ok(tx.some((x) => x === want || x.includes(want)), `${f}: "${want}" not rendered\n${tx.join("\n")}`);
    for (const no of s.absent) assert.ok(!tx.some((x) => x === no), `${f}: "${no}" must not be shown`);
    const acts = walkTree(d).filter((n) => n.action).map((n) => JSON.stringify(n.action));
    for (const a of s.actions) assert.ok(acts.includes(JSON.stringify(a)), `${f}: control ${JSON.stringify(a)} missing`);
    for (const g of s.gate.split(" ")) gates.add(g);
    // C2: the filters sit in a collapsible block (one summary line when nothing is ticked)
    if (s.view.search && s.view.search.filters) {
      assert.ok(walkTree(d).some((n) => n.tag === "details"), `${f}: collapsible block`);
    }
  }
  for (const g of ["PF1", "PF2", "PF3", "IL1", "IL2", "IL3", "CQ1", "CQ2", "CQ3", "CQ4", "AG1", "AG2", "V4", "C2"]) {
    assert.ok(gates.has(g), `no rendered check for ${g}`);
  }
});

test("T3: every leaf of every round-3 request is stated in the rendered tree; absent where not shown", () => {
  const all = files("walk.");
  assert.ok(all.length >= 150, `${all.length} walks`);
  const ROUND3 = /total_augment_sockets|"quality"|equipment_filters|"corrupted"/;
  for (const [f, w] of all) {
    const leaf = unstated(w.lang, w.view, w.body, w.exchange);
    assert.equal(leaf, null, `${f}: ${leaf}`);
    // V3: no filter block, and none of its leaves, on exchange, basic and by-name checks
    if (!w.view.search || !w.view.search.filters) {
      assert.ok(!ROUND3.test(JSON.stringify(w.body.query.filters || {})), `${f}: a round-3 leaf without its block`);
    }
  }
});

test("no raw API filter id is shown in any round-3 view, in either language", () => {
  const RAW = /(^|[^a-z_])(pdps|edps|dps|aps|crit|ar|ev|es|block|spirit|total_augment_sockets|rune_sockets|equipment_filters|type_filters|misc_filters)\s*[:：]/;
  for (const [f, w] of [...files("shown."), ...files("walk.")]) {
    setStrings(w.lang, tables[w.lang]);
    for (const x of texts(render(w.view))) assert.ok(!RAW.test(x), `${f}: raw filter id shown: "${x}"`);
  }
});

test("AG3: a rendered listing row holds price, currency and age only", () => {
  const [, s] = files("shown.ag_ages.").find(() => true) || [];
  assert.ok(s, "the AG flow");
  for (const lang of ["en", "zh-TW"]) {
    const [, w] = files(`shown.ag_ages.${lang}`)[0];
    setStrings(lang, tables[lang]);
    const tx = texts(render(w.view));
    for (const no of ["secret_seller", "SecretChar", "@secret_seller", "listing-id-", "whisper", "account"]) {
      assert.ok(!tx.some((x) => x.includes(no)), `${lang}: "${no}" reached the rendered rows`);
    }
    const block = w.view.prices.find((p) => p.kind === "listings");
    const rows = block.lines.filter((l) => /^[0-9.]+ exalted/.test(l));
    assert.equal(rows.length, 4, rows.join("\n"));
    for (const line of rows) assert.match(line, /^[0-9.]+ exalted( · .+)?$/, line);
  }
});

test("C2: a block the user opened stays open across re-renders until closed", () => {
  const [, w] = files("shown.pf_rows.en")[0];
  setStrings("en", tables.en);
  const doc = new FakeDocument();
  const root = doc.createElement("div");
  mount(doc, root, render(w.view), () => {});
  let d = doc.elements.filter((e) => e.tagName === "details").pop();
  assert.ok(!d.open, "closed while nothing is ticked");
  d.open = true;
  d.dispatch("toggle");
  mount(doc, root, render(w.view), () => {});
  d = doc.elements.filter((e) => e.tagName === "details").pop();
  assert.ok(d.open, "still open after a re-render");
  d.open = false;
  d.dispatch("toggle");
  mount(doc, root, render(w.view), () => {});
  d = doc.elements.filter((e) => e.tagName === "details").pop();
  assert.ok(!d.open, "closed again by the user");
});
