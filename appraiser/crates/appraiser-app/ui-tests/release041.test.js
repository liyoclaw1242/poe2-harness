// 0.4.1 front end (docs/research/2026-12-13-zh-unique-names-and-league-refresh.md): the
// league_refresh checkbox right under the league field (R9), and the saved-league notice in the
// settings window (L2, R14), in both languages; text nodes only.
import { test } from "node:test";
import assert from "node:assert/strict";
import { renderSettings, SETTINGS_FIELDS } from "../ui/render.js";
import { setStrings } from "../ui/strings.js";
import { tables, walkTree } from "./walk.js";

const texts = (d) => walkTree(d).filter((n) => typeof n.text === "string").map((n) => n.text);

test("R9: the league_refresh checkbox sits under the league field, with its help line", () => {
  const i = SETTINGS_FIELDS.findIndex((x) => x.name === "league");
  const f = SETTINGS_FIELDS[i + 1];
  assert.equal(f.name, "league_refresh");
  assert.equal(f.kind, "bool");
  for (const lang of ["en", "zh-TW"]) {
    setStrings(lang, tables[lang]);
    const tree = renderSettings({ values: { league_refresh: true } }, { league_refresh: true }, "");
    const tx = texts(tree);
    assert.ok(tx.includes(tables[lang]["set.league_refresh"]), lang);
    assert.ok(tx.includes(tables[lang]["help.league_refresh"]), lang);
    const box = walkTree(tree).find((n) => n.field === "league_refresh");
    assert.ok(box && box.type === "checkbox" && box.checked === true, lang);
  }
  assert.equal(tables["zh-TW"]["set.league_refresh"], "啟動時更新聯盟清單");
});

test("L2, R14: the saved-league notice shows in the settings window as text", () => {
  for (const lang of ["en", "zh-TW"]) {
    setStrings(lang, tables[lang]);
    const notice = tables[lang]["lg.saved_missing"].replace("{name}", "<b>Old League</b>");
    const tree = renderSettings({ values: {}, league_saved_missing: notice }, {}, "");
    assert.ok(texts(tree).includes(notice), lang);
    const none = renderSettings({ values: {} }, {}, "");
    assert.ok(!walkTree(none).some((n) => n.cls && n.cls.includes("league-missing")), lang);
  }
  assert.equal(tables["zh-TW"]["lg.saved_missing"], "已選聯盟「{name}」已不在最新清單，請到設定選新聯盟");
});
