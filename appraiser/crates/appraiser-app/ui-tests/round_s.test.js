// Round (s) front end: the update strip (UP3) in the panel and the settings window, the
// update-check setting with its help and privacy lines (UP4), the footer (PD1); text nodes only,
// closed action tags, no URL anywhere in the tree.
import { test } from "node:test";
import assert from "node:assert/strict";
import { render, renderSettings, updateStrip, SETTINGS_FIELDS } from "../ui/render.js";
import { mount } from "../ui/mount.js";
import { FakeDocument } from "./fake_dom.js";
import { setStrings } from "../ui/strings.js";
import { tables, walkTree } from "./walk.js";

const HOSTILE = "<img src=x onerror=alert(1)>";
const update = { text: "Version 0.2.0 is available", notes: `Notes\n${HOSTILE}` };

function actions(tree) {
  return walkTree(tree)
    .filter((n) => n.action)
    .map((n) => n.action);
}

test("UP3: the strip has the line, the notes as text, and three closed actions", () => {
  setStrings("en", tables.en);
  const strip = updateStrip(update);
  assert.equal(strip.length, 1);
  const acts = actions(strip[0]);
  assert.deepEqual(acts, [{ action: "update_open" }, { action: "update_skip" }, { action: "update_later" }]);
  const texts = walkTree(strip[0]).filter((n) => typeof n.text === "string").map((n) => n.text);
  assert.ok(texts.includes("Version 0.2.0 is available"));
  assert.ok(texts.includes(`Notes\n${HOSTILE}`), "notes as one text node");
  assert.ok(texts.includes(tables.en["update.notes"]));
  assert.deepEqual(updateStrip(null), []);
  assert.deepEqual(updateStrip({ text: "" }), []);
});

test("UP3: the panel shows the strip with and without an item; mounted as text only", () => {
  setStrings("zh-TW", tables["zh-TW"]);
  for (const view of [
    { open: false, update, notes: [] },
    { open: true, update, header: "x", rows: [], pseudo: [], absorbed: [], unmatched: [], prices: [], notes: [] },
  ]) {
    const tree = render(view);
    assert.ok(actions(tree).some((a) => a.action === "update_open"), JSON.stringify(view.open));
    const doc = new FakeDocument();
    const root = doc.createElement("div");
    mount(doc, root, tree, () => {});
    assert.ok(root.textContent.includes(HOSTILE), "hostile notes stay text");
  }
  const none = render({ open: false, notes: [] });
  assert.ok(!actions(none).some((a) => String(a.action).startsWith("update_")));
});

test("UP4, PD1: the setting, its help and privacy lines, the footer; the web page has no buttons", () => {
  for (const lang of ["en", "zh-TW"]) {
    setStrings(lang, tables[lang]);
    const f = SETTINGS_FIELDS.find((x) => x.name === "update_check");
    assert.equal(f.kind, "bool");
    assert.equal(f.help, "help.update_check");
    const s = {
      values: { update_check: true },
      about: "appraiser 0.1.0 · data pack 2026-12-01 · PoB 601768bd",
      update,
      update_status: null,
    };
    const tree = renderSettings(s, s.values, "");
    const texts = walkTree(tree).filter((n) => typeof n.text === "string").map((n) => n.text);
    assert.ok(texts.includes(tables[lang]["help.update_check"]), lang);
    assert.ok(texts.includes(tables[lang]["help.privacy"]), lang);
    assert.ok(texts.includes(s.about));
    const acts = actions(tree).map((a) => a.action);
    for (const a of ["check_updates", "open_releases", "open_issues", "update_open", "update_skip", "update_later"]) {
      assert.ok(acts.includes(a), `${lang}: ${a}`);
    }
    const web = renderSettings(s, s.values, "", { web: true });
    const webActs = actions(web).map((a) => a.action);
    for (const a of ["check_updates", "open_releases", "open_issues", "update_open"]) {
      assert.ok(!webActs.includes(a), `web: ${a}`);
    }
    // no URL is ever in the tree: the page only names closed actions
    assert.ok(!JSON.stringify(tree).includes("https://"));
  }
});
