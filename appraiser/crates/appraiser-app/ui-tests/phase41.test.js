// Phase 4.1 front end: the league step (B1-3), the missing Chinese lists (B2-2, B2-3), hotkey
// warnings next to the field (B5-3), the blocked key send message (B6-3).
import { test } from "node:test";
import assert from "node:assert/strict";
import { render, renderSettings } from "../ui/render.js";
import { setStrings } from "../ui/strings.js";
import { readFileSync } from "node:fs";
// F1 (deliberate update): labels come from the Rust tables; these tests read the English one
setStrings("en", JSON.parse(readFileSync(new URL("../i18n/en.json", import.meta.url), "utf8")));

function walk(node, out = []) {
  out.push(node);
  for (const c of node.children || []) walk(c, out);
  return out;
}
const texts = (d) => walk(d).filter((n) => typeof n.text === "string").map((n) => n.text).join("\n");
const actions = (d) => walk(d).filter((n) => n.action).map((n) => n.action);

const base = {
  open: true,
  header: "Gloom Loop",
  realm: "intl",
  rows: [{ index: 1, checked: true, text: "+52 to maximum Life", min: 46, max: null, step: 1, tier: null }],
  pseudo: [],
  absorbed: [],
  unmatched: [],
  prices: [],
  notes: [],
};

test("B1-3: no league: the list button, then a chooser, and no Trade", () => {
  const none = render({ ...base, error: "Choose a league first", need_league: { leagues: [] } });
  assert.ok(texts(none).includes("Choose a league first"));
  assert.ok(actions(none).some((a) => a.action === "refresh_leagues"));
  assert.ok(!actions(none).some((a) => a.action === "trade"), "no Trade without a league");
  const listed = render({ ...base, error: "Choose a league first", need_league: { leagues: ["A", "B"] } });
  const choose = actions(listed).filter((a) => a.action === "set_league");
  assert.deepEqual(choose.map((a) => a.league), ["A", "B"]);
  for (const a of choose) assert.deepEqual(Object.keys(a).sort(), ["action", "league"]);
});

test("B2-2: missing Chinese lists offer the download", () => {
  const d = render({ ...base, rows: [], need_zh_data: true, error: "Traditional Chinese lists are missing: appraiser data refresh --realm tw" });
  assert.ok(texts(d).includes("appraiser data refresh --realm tw"));
  const dl = actions(d).filter((a) => a.action === "refresh_data");
  assert.deepEqual(dl, [{ action: "refresh_data", realm: "tw" }]);
});

test("B6-3: the message shows when no panel is open", () => {
  const d = render({ open: false, notes: [], message: "The copy key could not be sent." });
  assert.ok(texts(d).includes("The copy key could not be sent."));
});

test("B5-3: hotkey warnings show next to the field", () => {
  const s = {
    path: "/x/settings.json",
    values: { hotkey: "Ctrl+D", locked_hotkey: "Ctrl+F3", focus_hotkey: "Ctrl+F1", realm: "intl", leagues: {} },
    leagues_by_realm: {},
    restart_fields: [],
    warnings: { hotkey: "this key is often bound in the game" },
    themes: ["dark"],
  };
  const t = texts(renderSettings(s));
  assert.ok(t.includes("this key is often bound in the game"));
  assert.equal(t.split("often bound").length - 1, 1, "only next to the hotkey field");
});
