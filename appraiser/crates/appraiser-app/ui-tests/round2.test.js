// Loop round 2 (section (m)) front end. T2: every new note, state, control and line is found in
// the element tree render.js builds from the application's view, in both languages. T3: the
// round-1 visibility walk over every request the panel can send, on the rendered tree.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { render, renderSettings, renderMenu } from "../ui/render.js";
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

// ---------------------------------------------------------------- T3

function fill(lang, key, params = {}) {
  let s = tables[lang][key];
  assert.ok(s !== undefined, `no key ${key}`);
  for (const [k, v] of Object.entries(params)) {
    const val = typeof v === "string" && v.startsWith("@") ? tables[lang][v.slice(1)] : String(v);
    s = s.split(`{${k}}`).join(val);
  }
  return s;
}
const STATUS = { securable: "opt.status.securable", available: "opt.status.available", onlineleague: "opt.status.onlineleague", online: "opt.status.online", any: "opt.status.any" };
const RARITY = { normal: "opt.rarity.normal", magic: "opt.rarity.magic", rare: "opt.rarity.rare", unique: "opt.rarity.unique", nonunique: "opt.rarity.nonunique" };
const fmt = (v) => {
  const r = Math.round(v * 100) / 100;
  return String(r);
};

function leaves(v, p = [], out = []) {
  if (v !== null && typeof v === "object") {
    for (const [k, x] of Object.entries(v)) leaves(x, [...p, k], out);
  } else out.push([p, v]);
  return out;
}

/** The first request leaf the rendered tree does not state, or null. */
export function unstated(lang, view, body, exchange) {
  setStrings(lang, tables[lang]);
  const d = render(view);
  const nodes = walk(d);
  const tx = texts(d);
  const has = (s) => tx.includes(s);
  const select = (action) => nodes.find((n) => n.tag === "select" && n.choose && n.choose.action === action);
  const rowOf = (index) => nodes.find((n) => n.tag === "div" && (n.cls === "row" || n.cls === "row on") && walk(n).some((c) => c.action && c.action.action === "toggle" && c.action.index === index));
  for (const [p, v] of leaves(body)) {
    const k = p.join(".");
    let ok = false;
    if (k === "sort.price") ok = true;
    else if (k === "query.status.option") {
      const s = select("set_status");
      ok = s ? s.value === v : has(fill(lang, "search.status_line", { status: "@" + STATUS[v] }));
    } else if (k === "query.filters.type_filters.filters.rarity.option") {
      const s = select("set_rarity");
      if (s) {
        if (s.value === "as-copied") {
          const opt = s.children.find((o) => o.value === "as-copied");
          ok = opt.children[0].text === fill(lang, "opt.rarity.as_copied", { rarity: "@" + RARITY[v] });
        } else ok = s.value === v;
      } else ok = has(fill(lang, "search.rarity_line", { rarity: "@" + RARITY[v] }));
    } else if (k === "query.filters.type_filters.filters.category.option") {
      ok = has(fill(lang, "search.category", { category: view._walk_class || v }));
    } else if (k === "query.name") ok = has(fill(lang, "search.name", { name: v }));
    else if (k === "query.type") ok = has(fill(lang, "search.base_type", { base: v }));
    else if (k === "query.filters.type_filters.filters.ilvl.min") ok = has(fill(lang, "search.ilvl", { level: v }));
    else if (k === "query.filters.misc_filters.filters.gem_level.min") ok = has(fill(lang, "search.gem_level", { level: fmt(v) }));
    else if (k.startsWith("query.filters.map_filters.filters.map_tier.")) {
      const mt = body.query.filters.map_filters.filters.map_tier;
      const range = mt.min !== undefined && mt.min === mt.max ? fmt(mt.min) : `${mt.min !== undefined ? fmt(mt.min) : ""}–${mt.max !== undefined ? fmt(mt.max) : ""}`;
      ok = has(fill(lang, "search.map_tier", { range }));
    } else if (k === "query.filters.misc_filters.filters.corrupted.option") ok = has(tables[lang][v === "true" ? "search.corrupted_yes" : "search.corrupted_no"]);
    else if (k === "query.filters.trade_filters.filters.price.option") {
      const s = select("set_price_currency");
      ok = !!s && s.value === v;
    } else if (p[0] === "query" && p[1] === "stats") {
      const g = body.query.stats[Number(p[2])];
      const count = g.type === "count";
      const ids = g.filters.map((f) => f.id);
      const countLine = (extra) => tx.some((t) => ids.every((i) => t.includes(i)) && t.includes(extra));
      if (p[3] === "type") ok = !count || countLine("");
      else if (p[3] === "value") ok = count && countLine("");
      else if (p[3] === "filters") {
        const f = g.filters[Number(p[4])];
        if (count) ok = p[5] === "id" ? countLine("") : countLine(fmt(v));
        else {
          const row = view.rows.find((r) => r.checked && r.stat_id === f.id);
          const ps = (view.pseudo || []).find((x) => x.id === f.id);
          if (row) {
            const el = rowOf(row.index);
            const box = el && walk(el).find((c) => c.type === "checkbox");
            const input = (which) => el && walk(el).find((c) => c.bound && c.bound.which === which);
            if (p[5] === "id") ok = !!box && box.checked;
            else ok = !!box && box.checked && Number(input(p[6]).value) === v;
          } else if (ps) {
            ok = has(ps.text) && (p[5] === "id" || ps.text.includes(fmt(v)));
          }
        }
      }
    }
    if (!ok) return `${k} = ${JSON.stringify(v)}`;
  }
  if (exchange) {
    const q = exchange.query;
    const line = fill(lang, "search.exchange", { want: q.want[0], have: q.have[0], status: "@" + STATUS[q.status.option] });
    for (const [p, v] of leaves(exchange)) {
      const k = p.join(".");
      const ok = k === "sort.have" || k === "engine" || (["query.status.option", "query.have.0", "query.want.0"].includes(k) && has(line));
      if (!ok) return `exchange ${k} = ${JSON.stringify(v)}`;
    }
  }
  return null;
}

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
