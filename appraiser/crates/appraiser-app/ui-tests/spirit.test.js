// The spirit (docs/research/2026-12-04-appraiser-spirit.md) front end: SP7 (the bubble, and
// Details equal to the panel's own tree, both languages), SP9 (motion: 30 animated motes in
// calm, none when off, paused or under reduced motion; animations only on spirit selectors), SP11
// (the three settings in the settings window and the localhost page), text nodes only.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { render, renderSettings, SETTINGS_FIELDS } from "../ui/render.js";
import { renderBubble, stageClasses, spiritClasses, animatedMotes, MOTES } from "../ui/spirit_render.js";
import { mount } from "../ui/mount.js";
import { FakeDocument } from "./fake_dom.js";
import { setStrings } from "../ui/strings.js";
import { tables, walkTree } from "./walk.js";

const here = path.dirname(fileURLToPath(import.meta.url));
const ui = (f) => fs.readFileSync(path.join(here, "../ui", f), "utf8");
function view(name) {
  const d = process.env.APPRAISER_UI_VIEWS;
  assert.ok(d, "APPRAISER_UI_VIEWS is set by the Rust test");
  return JSON.parse(fs.readFileSync(path.join(d, `${name}.json`), "utf8"));
}
const texts = (d) => walkTree(d).filter((n) => typeof n.text === "string").map((n) => n.text);
const LANGS = ["en", "zh-TW"];

test("SP7: the collapsed bubble says the label and one sentence, with the closed actions", () => {
  for (const lang of LANGS) {
    setStrings(lang, tables[lang]);
    const v = view(`spirit.${lang}.bubble`);
    assert.equal(v.spirit.open, true);
    assert.equal(v.spirit.expanded, false);
    const d = renderBubble(v);
    const tx = texts(d);
    assert.equal(tx[0], v.spirit.label);
    assert.equal(tx[1], v.spirit.line);
    assert.ok(v.spirit.line.length > 0 && !/\{[a-z_]+\}/.test(v.spirit.line), v.spirit.line);
    const acts = walkTree(d).filter((n) => n.action).map((n) => n.action.action);
    for (const a of ["spirit_details", "report", "close"]) assert.ok(acts.includes(a), `${lang}: ${a}`);
    assert.ok(tx.includes(tables[lang]["spirit.btn.details"]));
    // no Details content while collapsed
    assert.ok(!walkTree(d).some((n) => n.cls === "details"));
    // mounted as text nodes only
    const doc = new FakeDocument();
    const root = doc.createElement("div");
    mount(doc, root, d, () => {});
    assert.ok(doc.textNodes.includes(v.spirit.line));
  }
});

test("SP7: Details is the panel's own tree for the same view, in both languages", () => {
  for (const lang of LANGS) {
    setStrings(lang, tables[lang]);
    const v = view(`spirit.${lang}.details`);
    assert.equal(v.spirit.expanded, true);
    const d = renderBubble(v);
    const det = walkTree(d).find((n) => n.cls === "details");
    assert.ok(det, `${lang}: details`);
    assert.deepEqual(det.children[0], render(v), `${lang}: the panel tree`);
    const acts = walkTree(d).filter((n) => n.action && n.action.action === "spirit_details");
    assert.deepEqual(acts[0].action, { action: "spirit_details", open: false }, "Less");
  }
  assert.equal(renderBubble({ spirit: { open: false } }), null);
  assert.equal(renderBubble({ open: true }), null, "no spirit part: the panel presents");
});

test("SP9: motion classes and the count of moving motes", () => {
  const sp = { anchor: "br", look: "busy", motion: "calm", paused: false };
  assert.equal(stageClasses(sp), "stage anchor-br motion-calm");
  assert.equal(spiritClasses(sp), "spirit look-busy");
  assert.equal(animatedMotes(sp, false), MOTES);
  assert.equal(MOTES, 30);
  assert.equal(animatedMotes({ ...sp, motion: "off" }, false), 0);
  assert.equal(animatedMotes(sp, true), 0, "prefers-reduced-motion");
  assert.equal(animatedMotes({ ...sp, paused: true }, false), 0);
  assert.equal(stageClasses({ ...sp, paused: true }), "stage anchor-br motion-calm paused");
  // unknown values never reach a class name
  assert.equal(stageClasses({ anchor: "x\" onload", motion: "wild" }), "stage anchor-rm motion-calm");
  assert.equal(spiritClasses({ look: "<b>" }), "spirit look-idle");
  // the page draws exactly 30 motes
  const html = ui("spirit.html");
  assert.equal((html.match(/<i class="m"><\/i>/g) || []).length, MOTES);
});

test("SP9: every animation is on a spirit selector; paused, off and reduced motion stop them", () => {
  const css = ui("spirit.css");
  const flat = css.replace(/\/\*[\s\S]*?\*\//g, "").replace(/@keyframes[^{]*\{([^{}]*\{[^}]*\})*\s*\}/g, "").replace(/@media[^{]*\{/g, "");
  const rules = [...flat.matchAll(/([^{}]+)\{([^}]*)\}/g)];
  let animated = 0;
  for (const [, sel, body] of rules) {
    if (/animation/.test(body)) {
      animated++;
      for (const s of sel.split(",")) assert.ok(s.includes(".spirit"), `animation on ${s.trim()}`);
    }
  }
  assert.ok(animated >= 30, `${animated} animated rules`);
  assert.ok(!/animation/.test(ui("style.css")), "no animation in the shared stylesheet");
  assert.ok(/\.stage\.paused \.spirit \.m[^{]*\{ animation-play-state: paused; \}/.test(css));
  assert.ok(/\.stage\.motion-off \.spirit \.m[^{]*\{ animation: none; \}/.test(css));
  assert.ok(/@media \(prefers-reduced-motion: reduce\) \{\s*\.spirit \.m, \.spirit \.core, \.spirit \.orbit \{ animation: none; \}/.test(css));
  // transforms and opacity only
  for (const k of css.matchAll(/@keyframes [a-z-]+ \{([^@]*?)\}\s*\}/g)) {
    const props = [...k[1].matchAll(/([a-z-]+):/g)].map((m) => m[1]);
    for (const p of props) assert.ok(["transform", "opacity"].includes(p), `keyframe property ${p}`);
  }
});

test("SP11: the three spirit settings in the settings window and the localhost page", () => {
  const anchor = SETTINGS_FIELDS.find((f) => f.name === "spirit_anchor");
  assert.deepEqual(Object.keys(anchor.options), ["tl", "tr", "bl", "br", "rm"]);
  const motion = SETTINGS_FIELDS.find((f) => f.name === "spirit_motion");
  assert.deepEqual(Object.keys(motion.options), ["calm", "off"]);
  const linger = SETTINGS_FIELDS.find((f) => f.name === "spirit_linger_s");
  assert.equal(linger.kind, "number");
  assert.equal(linger.min, 0);
  assert.equal(linger.max, 60);
  for (const lang of LANGS) {
    setStrings(lang, tables[lang]);
    for (const web of [false, true]) {
      const s = { values: { spirit_anchor: "rm", spirit_motion: "calm", spirit_linger_s: 6, realm: "intl" } };
      const tx = texts(renderSettings(s, null, "", { web }));
      for (const k of ["set.spirit_anchor", "help.spirit_anchor", "set.spirit_motion", "help.spirit_motion", "set.spirit_linger_s", "help.spirit_linger_s", "opt.spirit_anchor.rm", "opt.spirit_motion.off"]) {
        assert.ok(tx.includes(tables[lang][k]), `${lang} web=${web}: ${k}`);
      }
    }
  }
});
