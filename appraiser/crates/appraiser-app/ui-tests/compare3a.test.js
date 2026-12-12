// Item compare, phase 3a (docs/research/2026-12-04-appraiser-compare-phase3a.md) front end, P7:
// the main-skill picker (the app's settings window only), the "(automatic)" / "(chosen)" marks on
// the build line and the compare header, the weapon-set header, "starting PoB…", the newer-build
// sentence and a stale choice's note, in both languages; text nodes only; no verdict word; the
// idle-stop setting's field.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { render, renderSettings, mainPicker } from "../ui/render.js";
import { setStrings } from "../ui/strings.js";
import { tables, walkTree } from "./walk.js";

const here = path.dirname(fileURLToPath(import.meta.url));
// the PoB version the views were made with: the committed harness reference's, read here (never
// from the view under test)
const POB_VERSION = JSON.parse(
  fs.readFileSync(path.join(here, "../../../../harness/tests/data/engine_reference.json"), "utf8"),
).ready.version;
function dir() {
  const d = process.env.APPRAISER_UI_VIEWS;
  assert.ok(d, "APPRAISER_UI_VIEWS is set by the Rust test");
  return path.join(d, "cp");
}
function view(lang, name) {
  return JSON.parse(fs.readFileSync(path.join(dir(), `p3a.${lang}.${name}.json`), "utf8"));
}
const texts = (d) => walkTree(d).filter((n) => typeof n.text === "string").map((n) => n.text);
const section = (v) => walkTree(render(v)).find((n) => n.cls === "compare");
const fill = (s, params) => Object.entries(params).reduce((x, [k, v]) => x.replace(`{${k}}`, v), s);
const LANGS = ["en", "zh-TW"];

test("P7: the picker renders in the app with Rust's labels, sends set_main_group, and never on the localhost page", () => {
  for (const lang of LANGS) {
    setStrings(lang, tables[lang]);
    for (const name of ["auto", "chosen"]) {
      const s = view(lang, name);
      const p = s.settings.build.picker;
      assert.ok(p && p.options.length >= 2, `${lang} ${name}: a picker`);
      const tree = walkTree(renderSettings(s.settings, null, "", { web: false }));
      const sel = tree.find((n) => n.cls === "main-pick");
      assert.ok(sel, `${lang} ${name}: the select`);
      assert.equal(sel.tag, "select");
      assert.deepEqual(sel.choose, { action: "set_main_group", key: "index" });
      assert.equal(sel.value, p.choice);
      assert.deepEqual(
        sel.children.map((o) => [o.value, texts(o)[0]]),
        p.options.map((o) => [o.index, o.label]),
        `${lang} ${name}: the options as Rust rendered them`,
      );
      // the automatic row is marked; automatic first
      assert.equal(p.options[0].index, 0);
      const t = tables[lang];
      assert.equal(p.options[0].label, fill(t["build.pick_auto"], { skill: "Sunder" }));
      const autoRow = fill(t["build.pick_row_auto"], { skill: "Sunder", set: fill(t["ws.both"], { n: "1" }), level: "20" });
      assert.ok(p.options.some((o) => o.index === 6 && o.label === autoRow), `${lang} ${name}: ${autoRow}`);
      // the localhost page: the build line with the main skill and its mark, no picker
      const web = walkTree(renderSettings(s.web, null, "", { web: true }));
      assert.ok(!web.some((n) => n.cls === "main-pick" || (n.choose && n.choose.action === "set_main_group")), `${lang} ${name}: a picker on the page`);
      assert.equal(s.web.build.picker, undefined, `${lang} ${name}: the page's view has no picker`);
      const mark = tables[lang][name === "chosen" ? "build.main_chosen" : "build.main_auto"];
      assert.ok(web.some((n) => typeof n.text === "string" && n.text === s.web.build.line && n.text.includes(mark)), `${lang} ${name}: the line on the page`);
      assert.deepEqual(mainPicker(s.settings.build, { web: true }), []);
    }
    // no build: no picker
    const none = walkTree(renderSettings({ ...view(lang, "auto").settings, build: null }, null, "", { web: false }));
    assert.ok(!none.some((n) => n.cls === "main-pick"));
  }
});

test("P7: the build line and the compare header say automatic or chosen and the weapon set", () => {
  for (const lang of LANGS) {
    setStrings(lang, tables[lang]);
    const t = tables[lang];
    for (const [name, mark, n] of [
      ["auto", t["build.main_auto"], 1],
      ["chosen", t["build.main_chosen"], 1],
      ["set2", t["build.main_chosen"], 2],
    ]) {
      const s = view(lang, name);
      const tx = texts(section(s.view));
      const header = s.view.compare.header;
      assert.ok(header && header.includes(mark), `${lang} ${name}: ${header}`);
      const set = fill(t["cmp.header"], { skill: "", mark: "", n: String(n) }).trim().split(" ").pop();
      assert.ok(header.endsWith(set), `${lang} ${name}: weapon set ${n} in ${header}`);
      assert.ok(tx.includes(header), `${lang} ${name}: the header rendered`);
      const app = walkTree(renderSettings(s.settings, null, "", { web: false }));
      assert.ok(app.some((n2) => n2.text === s.settings.build.line && n2.text.includes(mark)), `${lang} ${name}: the build line`);
      assert.ok(s.settings.build.line.includes(`PoB ${POB_VERSION}`), `${lang} ${name}: the PoB version`);
    }
    // the Set 2 group's option names its weapon set
    const p = view(lang, "set2").settings.build.picker;
    assert.ok(p.options.some((o) => o.label.includes(t["ws.set2"])), `${lang}: a Set 2 option`);
    assert.ok(p.options.some((o) => o.label.includes(fill(t["ws.both"], { n: "1" }))), `${lang}: a Both option`);
  }
});

test("P7: starting PoB…, the newer-build sentence and a stale choice's note render in both languages", () => {
  for (const lang of LANGS) {
    setStrings(lang, tables[lang]);
    const t = tables[lang];
    const st = view(lang, "starting");
    assert.equal(st.view.compare.state, "calculating");
    assert.ok(texts(section(st.view)).includes(t["cmp.starting"]), `${lang}: starting`);
    const nw = view(lang, "newer");
    const sentence = fill(t["build.newer"], { version: POB_VERSION });
    assert.equal(nw.pasted, sentence, `${lang}: the paste window's message`);
    assert.ok(texts(section(nw.view)).includes(sentence), `${lang}: the compare section`);
    assert.ok(walkTree(renderSettings(nw.settings, null, "", { web: false })).some((n) => n.text === sentence), `${lang}: the settings build line`);
    const stale = view(lang, "stale");
    assert.ok(stale.settings.build.line.includes(t["build.main_stale"]), `${lang}: the note`);
    assert.ok(walkTree(renderSettings(stale.settings, null, "", { web: false })).some((n) => n.text === stale.settings.build.line), `${lang}: the note rendered`);
  }
});

test("UI3 and edit 9: phase 3a's compare sections are text nodes only, no raw string or key in zh-TW", () => {
  for (const lang of LANGS) {
    setStrings(lang, tables[lang]);
    for (const name of ["auto", "chosen", "set2", "starting", "newer"]) {
      const sec = section(view(lang, name).view);
      for (const n of walkTree(sec)) {
        for (const k of Object.keys(n)) assert.ok(["tag", "cls", "children", "text"].includes(k), `${lang} ${name}: ${k}`);
      }
      if (lang === "zh-TW") {
        const tx = texts(sec).join("\n");
        for (const raw of ["automatic", "chosen", "weapon set", "Set 1", "Set 2", "Both", "starting", "cmp.", "build.", "ws."]) {
          assert.ok(!tx.includes(raw), `${name}: "${raw}" in\n${tx}`);
        }
      }
    }
    if (lang === "zh-TW") {
      const opts = view(lang, "set2").settings.build.picker.options.map((o) => o.label).join("\n");
      for (const raw of ["Set 1", "Set 2", "Both", "level", "automatic"]) assert.ok(!opts.includes(raw), `picker: "${raw}" in\n${opts}`);
    }
  }
});

const VERDICT = { en: ["better", "upgrade", "recommended", "worse"], "zh-TW": ["更好", "升級", "推薦", "較差"] };

test("no verdict word in phase 3a's rendered output", () => {
  for (const lang of LANGS) {
    setStrings(lang, tables[lang]);
    for (const name of ["auto", "chosen", "set2", "starting", "newer", "stale"]) {
      const s = view(lang, name);
      const out = [
        ...(s.view ? texts(section(s.view)) : []),
        ...(s.settings ? texts(renderSettings(s.settings, null, "", { web: false })) : []),
        s.pasted || "",
      ]
        .join("\n")
        .toLowerCase();
      for (const words of Object.values(VERDICT)) for (const w of words) assert.ok(!out.includes(w), `${lang} ${name}: "${w}"`);
    }
  }
});

test("edit 8: the idle-stop field: four numeric choices in both tables; the code never in a view", () => {
  for (const lang of LANGS) {
    setStrings(lang, tables[lang]);
    const s = view(lang, "chosen");
    assert.ok(!JSON.stringify([s.view, s.settings, s.web]).includes(s.code_head), `${lang}: the code in a view`);
    const tree = walkTree(renderSettings(s.settings, null, "", { web: false }));
    const sel = tree.find((n) => n.tag === "select" && n.field === "engine_idle_minutes");
    assert.ok(sel, `${lang}: the field`);
    assert.equal(sel.type, "number", "its choice goes back as a number");
    assert.deepEqual(sel.children.map((o) => o.value), ["0", "10", "30", "60"]);
    assert.deepEqual(sel.children.map((o) => texts(o)[0]), ["0", "10", "30", "60"].map((m) => tables[lang][`opt.engine_idle.${m}`]));
    assert.equal(sel.value, 0, "default never");
    assert.ok(tree.some((n) => n.text === tables[lang]["set.engine_idle_minutes"]));
    // the localhost page has the field too (the settings API carries the value)
    const web = walkTree(renderSettings(s.web, null, "", { web: true }));
    assert.ok(web.some((n) => n.tag === "select" && n.field === "engine_idle_minutes"), `${lang}: on the page`);
  }
});

test("edit 5: settings.js sends set_main_group with a whole-number index through menu_action", () => {
  const js = fs.readFileSync(path.join(here, "../ui/settings.js"), "utf8");
  assert.ok(js.includes('menuAction({ action: "set_main_group", index })'));
  assert.ok(js.includes("Number.isInteger(index)"));
  assert.ok(!js.includes('MENU_ACTIONS = ["check_updates", "update_open", "update_skip", "update_later", "open_releases", "open_issues", "remove_build", "set_main_group"'));
});
