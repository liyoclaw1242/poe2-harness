// The visibility walk (V2 of round 1, T3 of rounds 2 and 3), shared by the Node tests: the first
// request leaf the rendered tree does not state, or null. Not a test file itself.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { render } from "../ui/render.js";
import { setStrings } from "../ui/strings.js";

const here = path.dirname(fileURLToPath(import.meta.url));
export const tables = {
  en: JSON.parse(fs.readFileSync(path.join(here, "../i18n/en.json"), "utf8")),
  "zh-TW": JSON.parse(fs.readFileSync(path.join(here, "../i18n/zh-TW.json"), "utf8")),
};

export function walkTree(node, out = []) {
  out.push(node);
  for (const c of node.children || []) walkTree(c, out);
  return out;
}
const walk = walkTree;
const texts = (d) => walk(d).filter((n) => typeof n.text === "string").map((n) => n.text);

const FILTER_LEAVES = {
  "query.filters.type_filters.filters.ilvl.min": "ilvl",
  "query.filters.type_filters.filters.quality.min": "quality",
  "query.filters.equipment_filters.filters.total_augment_sockets.min": "sockets",
};
function filterRowLeaf(k) {
  if (FILTER_LEAVES[k]) return FILTER_LEAVES[k];
  const m = /^query\.filters\.equipment_filters\.filters\.([a-z]+)\.min$/.exec(k);
  if (m) return m[1];
  // round 5 WP2: the eight waystone property filters, each a row named by its filter
  const w = /^query\.filters\.map_filters\.filters\.(map_(packsize|magic_monsters|iir|rare_monsters|revives|bonus|gold|experience))\.min$/.exec(k);
  return w ? w[1] : null;
}
// round 5 UD2/WT4: the pseudo stats a filter row sends, by stat id
const PSEUDO_ROWS = {
  "pseudo.pseudo_number_of_unrevealed_prefix_mods": "unrevealed_prefix",
  "pseudo.pseudo_number_of_unrevealed_suffix_mods": "unrevealed_suffix",
  "pseudo.pseudo_number_of_uses_remaining": "uses_remaining",
};
/** A ticked, enabled item-filter row of this name, and its minimum field. */
function tickedRow(nodes, name) {
  const row = nodes.find((n) => n.filter === name);
  const box = row && walkTree(row).find((c) => c.type === "checkbox");
  const min = row && walkTree(row).find((c) => c.filterBound === name);
  return { row, ok: !!box && box.checked && !box.disabled && !!min, min };
}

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
    else if (k === "query.filters.type_filters.filters.ilvl.min" && !nodes.some((n) => n.filter === "ilvl")) ok = has(fill(lang, "search.ilvl", { level: v }));
    else if (k === "query.filters.misc_filters.filters.gem_level.min") ok = has(fill(lang, "search.gem_level", { level: fmt(v) }));
    else if (k.startsWith("query.filters.map_filters.filters.map_tier.") && nodes.some((n) => n.filter === "map_tier")) {
      // round 5 WT3: the tier row: min in its field, max its value
      const r = tickedRow(nodes, "map_tier");
      const value = r.row && walkTree(r.row).find((c) => c.cls === "fvalue");
      ok = r.ok && (k.endsWith(".min") ? Number(r.min.value) === v : !!value && value.children[0].text === fmt(v));
    } else if (k.startsWith("query.filters.map_filters.filters.map_tier.")) {
      const mt = body.query.filters.map_filters.filters.map_tier;
      const range = mt.min !== undefined && mt.min === mt.max ? fmt(mt.min) : `${mt.min !== undefined ? fmt(mt.min) : ""}–${mt.max !== undefined ? fmt(mt.max) : ""}`;
      ok = has(fill(lang, "search.map_tier", { range }));
    } else if (k === "query.filters.misc_filters.filters.corrupted.option" && select("set_corrupted")) {
      ok = select("set_corrupted").value === (v === "true" ? "yes" : "no");
    } else if (k === "query.filters.misc_filters.filters.corrupted.option") {
      ok = has(tables[lang][v === "true" ? "search.corrupted_yes" : "search.corrupted_no"]);
    } else if (k === "query.filters.trade_filters.filters.price.option") {
      const s = select("set_price_currency");
      ok = !!s && s.value === v;
    } else if (filterRowLeaf(k)) {
      // round 3: an item-filter row, ticked, with its minimum in the field
      const name = filterRowLeaf(k);
      const row = nodes.find((n) => n.filter === name);
      const box = row && walkTree(row).find((c) => c.type === "checkbox");
      const min = row && walkTree(row).find((c) => c.filterBound === name);
      ok = !!box && box.checked && !!min && Number(min.value) === v;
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
        else if (PSEUDO_ROWS[f.id]) {
          // round 5: an unrevealed or uses row, ticked, with its minimum in the field
          const r = tickedRow(nodes, PSEUDO_ROWS[f.id]);
          ok = r.ok && (p[5] === "id" || Number(r.min.value) === v);
        } else {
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

