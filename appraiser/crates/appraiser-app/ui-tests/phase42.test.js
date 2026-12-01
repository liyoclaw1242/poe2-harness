// Phase 4.2 front end: B8 (the configured league stays), B10 (two-line rows, key only in a
// title), F1 (labels from the Rust tables; nothing raw; no English left in Chinese; no
// user-visible literal in the pages).
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { render, renderSettings, renderMenu, renderLog, formPatch, leagueOptions } from "../ui/render.js";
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

test("B8-1, B8-2: a configured league not in the stored list is an option, selected, and an untouched Save sends no league", () => {
  setStrings("en", tables.en);
  const s = {
    path: "/x/settings.json",
    values: { realm: "intl", leagues: { intl: "Forbidden Rites" }, font_size: 14, hotkey: "Ctrl+F2", locked_hotkey: "Ctrl+F3", focus_hotkey: "Ctrl+F1", ui_language: "auto" },
    leagues_by_realm: {},
    league_options: { intl: [{ value: "", unstored: false }, { value: "Forbidden Rites", unstored: true }] },
    restart_fields: [],
    themes: ["dark"],
  };
  const opts = leagueOptions(s, "intl", "Forbidden Rites");
  const fr = opts.find((o) => o.value === "Forbidden Rites");
  assert.ok(fr, "present");
  assert.ok(fr.selected, "selected");
  assert.ok(fr.label.includes("Forbidden Rites") && fr.label !== "Forbidden Rites", "marked");
  assert.ok(opts.some((o) => o.value === ""), "the empty choice");
  // the select in the rendered form holds it
  const d = renderSettings(s);
  const sel = walk(d).find((n) => n.tag === "select" && n.field === "league");
  assert.equal(sel.value, "Forbidden Rites");
  const edited = JSON.parse(JSON.stringify(s.values));
  assert.deepEqual(formPatch(s.values, edited), {}, "untouched Save: no leagues key");
  edited.font_size = 16;
  assert.deepEqual(formPatch(s.values, edited), { font_size: 16 });
});

test("B10-1, B10-2, B10-4: a hostile row is two lines and the key is only in a title", () => {
  setStrings("zh-TW", tables["zh-TW"]);
  const key = "K".repeat(60);
  const view = {
    open: true,
    language: "zh-TW",
    header: "稀有 幽暗之環",
    realm: "intl",
    rows: [
      {
        index: 1,
        checked: true,
        text: "+24% 冰冷抗性 以及 一段很長很長很長的詞綴文字，沒有空格可以斷行",
        min: 22,
        max: 30,
        step: 1,
        tier_label: "T4 / 4（22–30）",
        tier_title: `${key} of the Brute`,
      },
    ],
    pseudo: [],
    absorbed: [],
    unmatched: [],
    prices: [],
    notes: [],
  };
  const d = render(view);
  const row = walk(d).find((n) => n.cls && n.cls.split(" ").includes("row"));
  assert.equal(row.children.length, 2, "two child blocks");
  const [one, two] = row.children;
  assert.ok(one.cls.includes("line1") && two.cls.includes("line2"));
  const inputs = walk(one).filter((n) => n.tag === "input");
  assert.deepEqual(inputs.map((i) => i.type), ["checkbox", "number", "number"]);
  assert.ok(texts(two).join("").includes("T4 / 4"));
  assert.ok(!texts(d).some((t) => t.includes(key)), "the key is never a text node");
  assert.ok(walk(two).some((n) => n.title && n.title.includes(key)), "the key is a title");
  const doc = new FakeDocument();
  const root = doc.createElement("div");
  mount(doc, root, d, () => {});
  assert.ok(!doc.textNodes.some((t) => t.includes(key)));
  assert.ok(doc.elements.some((e) => (e.attrs.title || "").includes(key)));
});

const views = () => {
  const dir = process.env.APPRAISER_UI_VIEWS;
  assert.ok(dir, "APPRAISER_UI_VIEWS is set by the Rust test");
  const f1 = path.join(dir, "f1");
  return fs
    .readdirSync(f1)
    .filter((f) => f.endsWith(".json"))
    .map((f) => [f, JSON.parse(fs.readFileSync(path.join(f1, f), "utf8"))]);
};

function tree(v) {
  if (v.kind === "panel") return render(v.view);
  if (v.kind === "menu") return renderMenu(v.view.menu, 0);
  return renderSettings(v.view);
}

const asciiRuns = (t) => (t.match(/[A-Za-z]{3,}/g) || []);

test("F1-6, F1-7: no raw key, no placeholder, no English left in the Chinese trees", () => {
  const all = views();
  assert.ok(all.length >= 20, `${all.length} flows`);
  const keys = new Set(Object.keys(tables.en));
  for (const [f, v] of all) {
    setStrings(v.lang, tables[v.lang]);
    const doc = new FakeDocument();
    const root = doc.createElement("div");
    mount(doc, root, tree(v), () => {});
    for (const t of doc.textNodes) {
      assert.ok(!keys.has(t.trim()), `${f}: raw key ${t}`);
      assert.ok(!/\{[a-z_]+\}/.test(t), `${f}: placeholder in ${t}`);
      if (v.lang === "zh-TW") {
        let rest = t;
        for (const a of [...v.allowed].sort((x, y) => y.length - x.length)) if (a) rest = rest.split(a).join(" ");
        rest = rest
          .split(/\s+/)
          .filter((w) => !/[._\-/\\]/.test(w))
          .join(" ");
        assert.deepEqual(asciiRuns(rest), [], `${f}: English left in ${JSON.stringify(t)}`);
      }
    }
  }
});

test("F1-6: the log window and the paste window in both languages", () => {
  for (const lang of ["en", "zh-TW"]) {
    setStrings(lang, tables[lang]);
    const d = renderLog(["2026-12-02T10:00:00.000Z\tprice\tsearch done"]);
    assert.ok(texts(d).join("").includes("search done"), "log lines stay as they are");
  }
});

test("F1-11: the pages hold no user-visible literal", () => {
  const ui = path.join(here, "../ui");
  for (const f of fs.readdirSync(ui)) {
    const t = fs.readFileSync(path.join(ui, f), "utf8");
    if (f.endsWith(".html")) {
      const between = [...t.matchAll(/>([^<]+)</g)].map((m) => m[1].trim()).filter((x) => x);
      for (const x of between) {
        assert.ok(/^[\s\d.,:;()…+\-–—/·]*$/.test(x) || x === "appraiser", `${f}: literal text ${JSON.stringify(x)}`);
      }
    }
    if (f.endsWith(".js")) {
      for (const m of t.matchAll(/\bt\(\s*(["'`])((?:(?!\1).)*)\1/g)) {
        assert.ok(!/[A-Za-z]{2,}/.test(m[2]), `${f}: literal t(${m[0]})`);
      }
      for (const m of t.matchAll(/textContent\s*=\s*(["'`])((?:(?!\1).)*)\1/g)) {
        assert.ok(!/[A-Za-z]{2,}/.test(m[2]), `${f}: literal textContent ${m[0]}`);
      }
    }
  }
});

test("help lines: every settings field has one, in both languages, none empty", () => {
  for (const lang of ["en", "zh-TW"]) {
    setStrings(lang, tables[lang]);
    for (const web of [false, true]) {
      const d = renderSettings({ values: { realm: "intl", leagues: {} }, restart_fields: [] }, undefined, "", { web });
      const fields = walk(d).filter((n) => n.cls === "field");
      assert.ok(fields.length >= 22, `${fields.length} fields`);
      for (const f of fields) {
        const help = walk(f).find((n) => n.cls === "help");
        assert.ok(help, `${lang}: a field without a help line`);
        const text = texts(help).join("").trim();
        assert.ok(text.length > 0 && !text.startsWith("help."), `${lang}: empty or raw help ${text}`);
      }
    }
  }
});

test("background upload: picking a file sends exactly one upload action with base64 and no name", async () => {
  setStrings("en", tables.en);
  const d = renderSettings({ values: { realm: "intl", leagues: {} }, restart_fields: [] });
  const doc = new FakeDocument();
  const root = doc.createElement("div");
  const sent = [];
  globalThis.FileReader = class {
    constructor() {
      this.listeners = {};
    }
    addEventListener(ev, f) {
      this.listeners[ev] = f;
    }
    readAsDataURL(file) {
      this.result = `data:image/png;base64,${Buffer.from(file.bytes).toString("base64")}`;
      queueMicrotask(() => this.listeners.load());
    }
  };
  mount(doc, root, d, (a) => sent.push(a));
  const input = doc.elements.find((e) => e.tagName === "input" && e.attrs.type === "file");
  assert.ok(input, "a file input");
  assert.equal(input.attrs.accept, "image/png,image/jpeg,image/webp");
  input.files = [{ name: "C:\\secret\\me.png", bytes: [0x89, 0x50, 0x4e, 0x47] }];
  input.dispatch("change");
  await new Promise((r) => setTimeout(r, 5));
  assert.equal(sent.length, 1);
  assert.deepEqual(Object.keys(sent[0]).sort(), ["action", "data_b64"]);
  assert.equal(sent[0].action, "upload_background");
  assert.equal(sent[0].data_b64, "iVBORw==");
  assert.ok(!JSON.stringify(sent).includes("secret"), "no file name or path");
  // the localhost page has no upload, only the help line
  const web = renderSettings({ values: { realm: "intl", leagues: {} }, restart_fields: [] }, undefined, "", { web: true });
  assert.ok(!walk(web).some((n) => n.type === "file"));
  assert.ok(texts(web).includes(tables.en["help.background_file_web"]));
});

test("display currency: the panel's three-way control carries the closed tag", () => {
  setStrings("zh-TW", tables["zh-TW"]);
  const view = {
    open: true,
    header: "x",
    realm: "intl",
    rows: [],
    pseudo: [],
    absorbed: [],
    unmatched: [],
    notes: [],
    prices: [{ kind: "converted", title: "換算估價", lines: ["最低 1 崇高石"] }],
    display_currency: "divine",
  };
  const d = render(view);
  const seg = walk(d).filter((n) => n.action && n.action.action === "set_display_currency");
  assert.deepEqual(seg.map((n) => n.action.currency), ["chaos", "exalted", "divine"]);
  assert.deepEqual(seg.map((n) => texts(n)[0]), ["混沌石", "崇高石", "神聖石"]);
  assert.ok(seg.find((n) => n.action.currency === "divine").cls.includes("on"));
});
