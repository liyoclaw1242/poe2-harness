// UI2: render() and mount() over the view-models exported by the Rust test.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { render } from "../ui/render.js";
import { mount } from "../ui/mount.js";
import { FakeDocument } from "./fake_dom.js";
import { setStrings } from "../ui/strings.js";
import { readFileSync } from "node:fs";
// F1 (deliberate update): labels come from the Rust tables; these tests read the English one
setStrings("en", JSON.parse(readFileSync(new URL("../i18n/en.json", import.meta.url), "utf8")));

const dir = process.env.APPRAISER_UI_VIEWS;

function views() {
  assert.ok(dir, "APPRAISER_UI_VIEWS is set by the Rust test");
  return fs
    .readdirSync(dir)
    .filter((f) => f.endsWith(".json"))
    .map((f) => [f, JSON.parse(fs.readFileSync(path.join(dir, f), "utf8"))]);
}

function walk(node, out) {
  out.push(node);
  for (const c of node.children || []) walk(c, out);
  return out;
}

function texts(desc) {
  return walk(desc, [])
    .filter((n) => typeof n.text === "string")
    .map((n) => n.text);
}

function withAction(desc, name) {
  return walk(desc, []).filter((n) => n.action && n.action.action === name);
}

test("every row, absorbed line, note and price line appears", () => {
  const all = views();
  assert.ok(all.length >= 5);
  for (const [f, v] of all) {
    const t = texts(render(v)).join("\n");
    const want = [
      v.header,
      ...v.rows.map((r) => r.text),
      ...v.pseudo.map((p) => p.text),
      ...v.absorbed,
      ...v.unmatched,
      ...v.notes,
      ...v.prices.flatMap((p) => p.lines),
    ];
    for (const w of want) assert.ok(t.includes(w), `${f}: missing ${w}`);
  }
});

test("checkboxes toggle their own row; controls carry exactly their action", () => {
  for (const [f, v] of views()) {
    const d = render(v);
    const toggles = withAction(d, "toggle");
    assert.deepEqual(
      toggles.map((n) => n.action.index),
      v.rows.map((r) => r.index),
      f,
    );
    for (const n of toggles) assert.deepEqual(Object.keys(n.action).sort(), ["action", "index"]);
    for (const name of ["search", "trade", "report", "close"]) {
      const c = withAction(d, name);
      assert.equal(c.length, 1, `${f}: ${name}`);
      assert.deepEqual(c[0].action, { action: name });
    }
  }
});

test("hostile item names stay text", () => {
  const hostile = views().filter(([, v]) => v.hostile);
  assert.equal(hostile.length, 2);
  for (const [f, v] of hostile) {
    const d = render(v);
    assert.ok(texts(d).some((t) => t.includes(v.hostile)), f);
    const doc = new FakeDocument();
    const root = doc.createElement("div");
    const sent = [];
    mount(doc, root, d, (a) => sent.push(a));
    assert.ok(doc.textNodes.some((t) => t.includes(v.hostile)), `${f}: text node`);
    for (const e of doc.elements) {
      // (l) V1 adds the closed-set selects of the Search options block; (n) C2 the collapsible
      // item-filter block (deliberate updates)
      assert.ok(["div", "span", "label", "input", "button", "h1", "h2", "ul", "li", "a", "p", "select", "option", "details", "summary"].includes(e.tagName), e.tagName);
    }
  }
});

test("mount wires clicks to actions and builds nothing from markup", () => {
  const [, v] = views().find(([f]) => f === "self_test.json");
  const doc = new FakeDocument();
  const root = doc.createElement("div");
  const sent = [];
  mount(doc, root, render(v), (a) => sent.push(a));
  const buttons = doc.elements.filter((e) => e.tagName === "button");
  const search = buttons.find((b) => b.textContent === "Search");
  search.dispatch("click");
  assert.deepEqual(sent, [{ action: "search" }]);
  // (m) deliberate update: the Search options block now has a checkbox of its own (UC2) above
  // the rows, so the first row's box is found among the last ones
  const boxes = doc.elements.filter((e) => e.tagName === "input" && e.attrs.type === "checkbox");
  const box = boxes[boxes.length - v.rows.length];
  box.dispatch("change");
  assert.equal(sent[1].action, "toggle");
  assert.equal(sent[1].index, v.rows[0].index);
  // (n) deliberate update: the item-filter minimums are number fields too; take a row's bound
  const min = doc.elements.find((e) => e.tagName === "input" && e.attrs.type === "number" && e.className === "bound min");
  if (min) {
    min.value = "7";
    min.dispatch("change");
    const last = sent[sent.length - 1];
    assert.equal(last.action, "set_bound");
    assert.ok(Number.isFinite(last.min) || last.min === null);
  }
  // mounting again replaces the content
  mount(doc, root, render(v), () => {});
  assert.equal(root.children.length, 1);
});
