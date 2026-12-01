// Loop round 2 (section (m)) front end. T2: every new note, state, control and line is found in
// the element tree render.js builds from the application's view, in both languages. T3: the
// round-1 visibility walk over every request the panel can send, on the rendered tree.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { render, renderSettings, renderMenu } from "../ui/render.js";
import { unstated } from "./walk.js";
import { setStrings } from "../ui/strings.js";

const here = path.dirname(fileURLToPath(import.meta.url));
const tables = {
  en: JSON.parse(fs.readFileSync(path.join(here, "../i18n/en.json"), "utf8")),
  "zh-TW": JSON.parse(fs.readFileSync(path.join(here, "../i18n/zh-TW.json"), "utf8")),
};

function files(prefix) {
  const dir = process.env.APPRAISER_UI_VIEWS;
  assert.ok(dir, "APPRAISER_UI_VIEWS is set by the Rust test");
  const d = path.join(dir, "r2");
  return fs
    .readdirSync(d)
    .filter((f) => f.startsWith(prefix))
    .sort()
    .map((f) => [f, JSON.parse(fs.readFileSync(path.join(d, f), "utf8"))]);
}

function walk(node, out = []) {
  out.push(node);
  for (const c of node.children || []) walk(c, out);
  return out;
}
const texts = (d) => walk(d).filter((n) => typeof n.text === "string").map((n) => n.text);
const sameAction = (a, b) => JSON.stringify(a) === JSON.stringify(b);

function rendered(kind, view) {
  if (kind === "settings") return renderSettings(view);
  if (kind === "menu") return renderMenu(view);
  return render(view);
}

test("T2: every round-2 note, state, control and line is in the rendered tree, in both languages", () => {
  const all = files("shown.");
  assert.ok(all.length >= 30, `${all.length} flows`);
  const gates = new Set();
  for (const [f, s] of all) {
    setStrings(s.lang, tables[s.lang]);
    const d = rendered(s.kind, s.view);
    const tx = texts(d);
    for (const want of s.texts) assert.ok(tx.some((x) => x === want || x.includes(want)), `${f}: "${want}" not rendered\n${tx.join("\n")}`);
    for (const no of s.absent) assert.ok(!tx.some((x) => x.includes(no)), `${f}: "${no}" must not be shown`);
    const acts = walk(d).filter((n) => n.action).map((n) => n.action);
    for (const a of s.actions) assert.ok(acts.some((x) => sameAction(x, a)), `${f}: control ${JSON.stringify(a)} missing`);
    for (const g of s.gate.split(" ")) gates.add(g);
  }
  for (const g of ["UC1", "UC2", "UC3", "UC4", "UL1", "UL2", "UL3", "UL4", "TD3", "SC1", "SC4", "SC5", "LG1", "LG2", "LG4", "JS1", "JS2"]) {
    assert.ok(gates.has(g), `no rendered check for ${g}`);
  }
});

test("T3: every leaf of every request the panel can send is stated in the rendered tree", () => {
  const all = files("walk.");
  assert.ok(all.length >= 60, `${all.length} walks`);
  let exchanges = 0;
  for (const [f, w] of all) {
    const leaf = unstated(w.lang, w.view, w.body, w.exchange);
    assert.equal(leaf, null, `${f}: ${leaf}`);
    if (w.exchange) exchanges++;
  }
  assert.ok(exchanges >= 2, "the TW exchange check is walked in both languages");
  // the walk itself catches a hidden constraint
  const [, w] = all.find(([f]) => f.startsWith("walk.rare_ring.en"));
  const hidden = JSON.parse(JSON.stringify(w.body));
  hidden.query.filters.misc_filters = { filters: { quality: { min: 20 } } };
  assert.match(unstated("en", w.view, hidden, null), /quality/);
  const status = JSON.parse(JSON.stringify(w.body));
  status.query.status.option = "online";
  assert.match(unstated("en", w.view, status, null), /status/);
});
