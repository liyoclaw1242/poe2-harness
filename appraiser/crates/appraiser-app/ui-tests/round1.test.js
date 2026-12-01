// Loop round 1 front end: V1 (the Search options block), LT2/LT3, LT4/PC3, SA1, CL1/CL3, PC2's
// settings field with its help line, and the closed-set choice wiring.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { render, renderSettings, searchOptions, SETTINGS_FIELDS } from "../ui/render.js";
import { mount } from "../ui/mount.js";
import { setStrings } from "../ui/strings.js";
import { FakeDocument } from "./fake_dom.js";

const here = path.dirname(fileURLToPath(import.meta.url));
const tables = {
  en: JSON.parse(fs.readFileSync(path.join(here, "../i18n/en.json"), "utf8")),
  "zh-TW": JSON.parse(fs.readFileSync(path.join(here, "../i18n/zh-TW.json"), "utf8")),
};

function walk(node, out = []) {
  out.push(node);
  for (const c of node.children || []) walk(c, out);
  return out;
}
const texts = (d) => walk(d).filter((n) => typeof n.text === "string").map((n) => n.text);

const search = {
  title: "Search options",
  item_search: true,
  status: { label: "Listing type", value: "securable", options: [{ value: "securable", label: "Instant Buyout" }, { value: "available", label: "Instant Buyout and In Person" }] },
  rarity: { label: "Rarity", value: "as-copied", options: [{ value: "as-copied", label: "As copied: Normal" }, { value: "magic", label: "Magic" }] },
  price_currency: { label: "Buyout currency", value: "any", options: [{ value: "any", label: "Any (no filter)" }, { value: "divine", label: "Divine Orb" }] },
  ilvl: { text: "Item level at least 15", on: true, toggle: true },
  lines: ["Category: Boots", "Base type: Iron Greaves"],
};

function panelView(extra = {}) {
  return {
    open: true,
    header: "Normal Iron Greaves (Boots)",
    realm: "intl",
    rows: [{ index: 1, checked: true, text: "+10 to Strength", min: 9, max: null, step: 1 }],
    pseudo: [],
    prices: [],
    notes: [],
    trade_link: "https://www.pathofexile.com/trade2/search/poe2/Test?q=%7B%7D",
    search,
    ...extra,
  };
}

test("V1: the Search options block shows every part of the check, the choices as closed-set selects", () => {
  setStrings("en", tables.en);
  const d = render(panelView());
  const all = walk(d);
  const selects = all.filter((n) => n.tag === "select" && n.choose);
  assert.deepEqual(
    selects.map((s) => [s.choose.action, s.choose.key, s.value]),
    [
      ["set_status", "status", "securable"],
      ["set_rarity", "rarity", "as-copied"],
      ["set_price_currency", "currency", "any"],
    ],
  );
  const ilvl = all.find((n) => n.tag === "input" && n.action && n.action.action === "set_ilvl_filter");
  assert.deepEqual(ilvl.action, { action: "set_ilvl_filter", on: false }, "unticking sends on: false");
  const tx = texts(d);
  for (const s of ["Search options", "Item level at least 15", "Category: Boots", "Base type: Iron Greaves"]) {
    assert.ok(tx.includes(s), s);
  }
  // the block sits above the modifiers
  const iOpts = tx.indexOf("Search options");
  const iMods = tx.indexOf(tables.en["sec.modifiers"]);
  assert.ok(iOpts >= 0 && iOpts < iMods);
});

test("LT4, PC3: an exchange check shows no listing-type or currency control", () => {
  const d = el(searchOptions({ title: "Search options", item_search: false, lines: ["Base type: Exalted Orb"] }));
  assert.equal(walk(d).filter((n) => n.tag === "select").length, 0);
});
function el(children) {
  return { tag: "div", children };
}

test("SA1, CL1, CL3: select all / clear all above the rows; Copy link beside Trade, absent without a league", () => {
  setStrings("en", tables.en);
  const acts = (d) => walk(d).filter((n) => n.action).map((n) => n.action.action);
  const d = render(panelView());
  for (const a of ["select_all", "clear_all", "trade", "copy_link"]) assert.ok(acts(d).includes(a), a);
  assert.ok(texts(d).includes("Copy link"));
  const n = render(panelView({ need_league: { leagues: [] }, trade_link: "" }));
  assert.ok(!acts(n).includes("copy_link"));
  assert.ok(!acts(n).includes("trade"));
});

test("LT2, LT3: an empty Instant Buyout result offers one button; the listing block names the type", () => {
  for (const lang of ["en", "zh-TW"]) {
    setStrings(lang, tables[lang]);
    const d = render(
      panelView({
        offer_available: true,
        result_status: "Searched as: Instant Buyout",
        prices: [{ kind: "listings", title: "Listings", lines: ["0 of 0"] }],
      }),
    );
    const btn = walk(d).find((n) => n.action && n.action.action === "search_as");
    assert.deepEqual(btn.action, { action: "search_as", status: "available" });
    const tx = texts(d);
    assert.ok(tx.includes(tables[lang]["lt.empty_securable"]));
    assert.ok(tx.includes(tables[lang]["lt.search_available"]));
    assert.ok(tx.includes("Searched as: Instant Buyout"));
  }
  setStrings("en", tables.en);
  const none = render(panelView({ offer_available: false }));
  assert.ok(!walk(none).some((n) => n.action && n.action.action === "search_as"), "no offer, no button");
});

test("PC2: the settings form has the buyout currency with its help line, in both languages", () => {
  const f = SETTINGS_FIELDS.find((x) => x.name === "price_currency");
  assert.ok(f, "field");
  assert.deepEqual(Object.keys(f.options), ["any", "exalted_divine", "exalted", "divine", "chaos"]);
  for (const lang of ["en", "zh-TW"]) {
    setStrings(lang, tables[lang]);
    const d = renderSettings({ path: "/x/settings.json", values: { price_currency: "exalted_divine", realm: "intl", leagues: {} }, league_options: {}, restart_fields: [], themes: ["dark"] });
    const tx = texts(d);
    assert.ok(tx.includes(tables[lang]["set.price_currency"]), lang);
    assert.ok(tx.includes(tables[lang]["help.price_currency"]), lang);
    const sel = walk(d).find((n) => n.tag === "select" && n.field === "price_currency");
    assert.equal(sel.value, "exalted_divine");
  }
});

test("C1: a closed-set choice sends its act tag with the chosen value only", () => {
  setStrings("en", tables.en);
  const doc = new FakeDocument();
  const root = doc.createElement("div");
  const got = [];
  mount(doc, root, render(panelView()), (a) => got.push(a));
  const sel = doc.elements.find((e) => e.tagName === "select" && e.className === "opt-select");
  sel.value = "available";
  sel.dispatch("change");
  assert.deepEqual(got.at(-1), { action: "set_status", status: "available" });
});
