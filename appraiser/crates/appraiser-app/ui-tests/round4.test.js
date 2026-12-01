// Loop round 4 (section (o)) front end. T2: the expanded row in the tree render.js builds, in
// both languages; T3/V2: no raw id or key in it; KD3: no canary in any rendered view; TX3: site
// text stays text; Z3: a click sends an index, never content.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { render } from "../ui/render.js";
import { mount } from "../ui/mount.js";
import { setStrings } from "../ui/strings.js";
import { FakeDocument } from "./fake_dom.js";
import { tables, walkTree } from "./walk.js";

function files(prefix) {
  const dir = process.env.APPRAISER_UI_VIEWS;
  assert.ok(dir, "APPRAISER_UI_VIEWS is set by the Rust test");
  const d = path.join(dir, "r4");
  return fs.readdirSync(d).filter((f) => f.startsWith(prefix)).sort().map((f) => [f, JSON.parse(fs.readFileSync(path.join(d, f), "utf8"))]);
}
const texts = (d) => walkTree(d).filter((n) => typeof n.text === "string").map((n) => n.text);

test("T2: the listing rows, the expanded detail and its marks are in the rendered tree, in both languages", () => {
  const all = files("shown.");
  assert.equal(all.length, 8);
  const gates = new Set();
  for (const [f, s] of all) {
    setStrings(s.lang, tables[s.lang]);
    const d = render(s.view);
    const tx = texts(d);
    for (const want of s.texts) assert.ok(tx.some((x) => x === want || x.includes(want)), `${f}: "${want}" not rendered\n${tx.join("\n")}`);
    for (const no of s.absent) assert.ok(!tx.some((x) => x.includes(no)), `${f}: "${no}" must not be shown`);
    const acts = walkTree(d).filter((n) => n.action).map((n) => JSON.stringify(n.action));
    for (const a of s.actions) assert.ok(acts.includes(JSON.stringify(a)), `${f}: control ${JSON.stringify(a)} missing`);
    // XR3: the mark is a class and a label, not a colour alone
    if (s.name === "xr_marked") assert.ok(walkTree(d).some((n) => typeof n.cls === "string" && n.cls.includes("in-search")));
    for (const g of s.gate.split(" ")) gates.add(g);
  }
  for (const g of ["XR1", "XR2", "XR3", "XR6", "TX1", "TX2", "KD5", "IX"]) assert.ok(gates.has(g), `no rendered check for ${g}`);
});

test("V2: no stat id, listing or item id, filter key or i18n key in the rendered detail", () => {
  const RAW = /(explicit|implicit|fractured|rune|crafted|enchant|desecrated)\.stat_|listing-\d|item-id|_filters|\bxr\.[a-z_.]+|\bopt\.[a-z_.]+/;
  for (const [f, s] of [...files("shown."), ...files("canary.")]) {
    setStrings(s.lang, tables[s.lang]);
    for (const x of texts(render(s.view))) assert.ok(!RAW.test(x), `${f}: raw id or key shown: "${x}"`);
  }
});

test("KD3: no canary marker in any rendered view, in either language", () => {
  const all = files("canary.");
  assert.ok(all.length >= 10);
  for (const [f, s] of all) {
    setStrings(s.lang, tables[s.lang]);
    for (const x of texts(render(s.view))) assert.ok(!x.includes("CANARY"), `${f}: ${x}`);
  }
});

test("TX3, Z3: a hostile line stays text; a click sends an index only", () => {
  setStrings("en", tables.en);
  const [, s] = files("shown.xr_expanded.en")[0];
  const view = JSON.parse(JSON.stringify(s.view));
  const hostile = "<img src=x onerror=alert(1)>";
  view.detail.groups[0].lines[0].text = hostile;
  const doc = new FakeDocument();
  const root = doc.createElement("div");
  const sent = [];
  mount(doc, root, render(view), (a) => sent.push(a));
  assert.ok(doc.textNodes.some((t) => t.includes(hostile)), "rendered as those characters");
  assert.ok(!doc.elements.some((e) => e.tagName === "img"));
  const btn = doc.elements.find((e) => e.tagName === "button" && e.className.includes("expand"));
  btn.dispatch("click");
  assert.equal(Object.keys(sent.at(-1)).sort().join(","), sent.at(-1).action === "collapse_listing" ? "action" : "action,index");
});
