// The spirit (docs/research/2026-12-04-appraiser-spirit.md) front end: SP7 (the bubble, and
// Details equal to the panel's own tree, both languages), SP9 (motion, by the CSS cascade: 30
// moving motes in calm, none when off, paused or under reduced motion; animations only on spirit
// selectors), the bubble's measured height (code review finding 2), SP11
// (the three settings in the settings window and the localhost page), text nodes only.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { render, renderSettings, SETTINGS_FIELDS } from "../ui/render.js";
import { renderBubble, stageClasses, spiritClasses, measureBubble, MOTES } from "../ui/spirit_render.js";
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

// ---- a small cascade: which rule's animation wins for an element (class selectors and the
// descendant combinator, the forms spirit.css uses; :nth-child only sets timing, never a name)
function parseCss(css, reducedMotion) {
  let flat = css.replace(/\/\*[\s\S]*?\*\//g, "").replace(/@keyframes[^{]*\{([^{}]*\{[^}]*\})*\s*\}/g, "");
  flat = flat.replace(/@media \(prefers-reduced-motion: reduce\) \{([\s\S]*?\})\s*\}/g, (_, body) => (reducedMotion ? body : ""));
  assert.ok(!/@media/.test(flat), "only the reduced-motion media query");
  const rules = [];
  for (const [, sel, body] of flat.matchAll(/([^{}]+)\{([^}]*)\}/g)) {
    for (const one of sel.split(",")) rules.push({ sel: one.trim(), body, order: rules.length });
  }
  return rules;
}
const compound = (c) => ({ tag: (c.match(/^[a-z]+/) || [""])[0], classes: [...c.matchAll(/\.([a-z0-9-]+)/g)].map((m) => m[1]), pseudo: /:/.test(c) });
const fits = (c, e) => !c.pseudo && (!c.tag || c.tag === e.tag) && c.classes.every((k) => e.classes.includes(k));
function matches(sel, chain) {
  const parts = sel.split(/\s+/).map(compound);
  if (!fits(parts[parts.length - 1], chain[chain.length - 1])) return false;
  let i = chain.length - 2;
  for (let p = parts.length - 2; p >= 0; p--) {
    while (i >= 0 && !fits(parts[p], chain[i])) i--;
    if (i < 0) return false;
    i--;
  }
  return true;
}
const specificity = (sel) => sel.split(/\s+/).map(compound).reduce((n, c) => n + c.classes.length * 10 + (c.pseudo ? 10 : 0) + (c.tag ? 1 : 0), 0);
/** The winning animation-name (from `animation` or `animation-name`) and play state. */
function computed(rules, chain) {
  let name = null;
  let play = null;
  for (const r of rules.filter((r) => matches(r.sel, chain)).sort((a, b) => specificity(a.sel) - specificity(b.sel) || a.order - b.order)) {
    const short = /(^|;)\s*animation:\s*([^;]+)/.exec(r.body);
    if (short) name = short[2].trim().split(/\s+/)[0];
    const long = /animation-name:\s*([^;]+)/.exec(r.body);
    if (long) name = long[1].trim();
    const ps = /animation-play-state:\s*([^;]+)/.exec(r.body);
    if (ps) play = ps[1].trim();
  }
  return { name, play };
}
/** The spirit page's elements from spirit.html, under a stage with the given classes. */
function chains(stageCls, spiritCls) {
  const html = ui("spirit.html");
  const root = [{ tag: "html", classes: ["spirit-root"] }, { tag: "body", classes: ["spirit-page"] }, { tag: "div", classes: stageCls.split(" ") }, { tag: "div", classes: spiritCls.split(" ") }];
  const out = [];
  for (const box of ["orbit", "tail"]) {
    const inner = new RegExp(`<div class="${box}">([^]*?)</div>`).exec(html)[1];
    const n = (inner.match(/<i class="m"><\/i>/g) || []).length;
    for (let k = 0; k < n; k++) out.push([...root, { tag: "div", classes: [box] }, { tag: "i", classes: ["m"] }]);
  }
  return { motes: out, orbit: [...root, { tag: "div", classes: ["orbit"] }], core: [...root, { tag: "div", classes: ["core"] }] };
}
const moving = (rules, c) => c.motes.filter((m) => { const x = computed(rules, m); return x.name && x.name !== "none" && x.play !== "paused"; }).length;

test("SP9: motion classes; 30 motes move in calm, none when off, paused or under reduced motion", () => {
  const sp = { anchor: "br", look: "busy", motion: "calm", paused: false };
  assert.equal(stageClasses(sp), "stage anchor-br motion-calm");
  assert.equal(spiritClasses(sp), "spirit look-busy");
  assert.equal(stageClasses({ ...sp, paused: true }), "stage anchor-br motion-calm paused");
  // unknown values never reach a class name
  assert.equal(stageClasses({ anchor: "x\" onload", motion: "wild" }), "stage anchor-rm motion-calm");
  assert.equal(spiritClasses({ look: "<b>" }), "spirit look-idle");
  const css = ui("spirit.css");
  const normal = parseCss(css, false);
  const reduced = parseCss(css, true);
  for (const look of ["idle", "busy", "attention"]) {
    const spirit = spiritClasses({ look });
    const calm = chains(stageClasses({ ...sp, motion: "calm" }), spirit);
    assert.equal(calm.motes.length, MOTES);
    assert.equal(MOTES, 30);
    assert.equal(moving(normal, calm), 30, `${look}: calm`);
    assert.equal(moving(normal, chains(stageClasses({ ...sp, motion: "off" }), spirit)), 0, `${look}: off`);
    assert.equal(moving(normal, chains(stageClasses({ ...sp, paused: true }), spirit)), 0, `${look}: paused`);
    assert.equal(moving(reduced, calm), 0, `${look}: reduced motion`);
    // the orbit and the core stop too under reduced motion, a busy orbit included
    for (const part of ["orbit", "core"]) {
      const x = computed(reduced, calm[part]);
      assert.ok(x.name === null || x.name === "none", `${look} ${part} under reduced motion: ${x.name}`);
    }
  }
  assert.equal(computed(normal, chains("stage anchor-rm motion-calm", "spirit look-busy").orbit).name, "sp-spin", "busy spins normally");
});

test("SP9: every animation is on a spirit selector, keyframes move transforms and opacity only", () => {
  const css = ui("spirit.css");
  for (const r of parseCss(css, true)) {
    if (/animation/.test(r.body)) assert.ok(r.sel.includes(".spirit"), `animation on ${r.sel}`);
  }
  assert.ok(!/animation/.test(ui("style.css")), "no animation in the shared stylesheet");
  for (const k of css.matchAll(/@keyframes [a-z-]+ \{([^@]*?)\}\s*\}/g)) {
    const props = [...k[1].matchAll(/([a-z-]+):/g)].map((m) => m[1]);
    for (const p of props) assert.ok(["transform", "opacity"].includes(p), `keyframe property ${p}`);
  }
});

test("code review finding 2: a tall bubble reports its whole height, borders included", () => {
  // cut by a small window: 150 px shown, 600 px of content, 2 px of borders
  assert.deepEqual(measureBubble({ offsetWidth: 420, offsetHeight: 150, clientHeight: 148, scrollHeight: 600 }), { w: 420, h: 602 });
  assert.deepEqual(measureBubble({ offsetWidth: 360, offsetHeight: 100, clientHeight: 98, scrollHeight: 98 }), { w: 360, h: 100 });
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

// ---- the 2026-12-04 audits (display and interaction) ----
import { makeReporter, makeViewGate } from "../ui/spirit_render.js";
import { onPanelKey } from "../ui/mount.js";

test("audit: every new bubble is measured again, even at the last one's size", () => {
  const sent = [];
  const report = makeReporter((a) => sent.push(a));
  report({ open: true, w: 420, h: 160, scale: 1, openSeq: 1 });
  report({ open: true, w: 420, h: 160, scale: 1, openSeq: 1 });
  assert.equal(sent.length, 1, "the same bubble at the same size: once");
  report({ open: true, w: 420, h: 160, scale: 1, openSeq: 2 });
  assert.equal(sent.length, 2, "a replaced bubble at the same size: again");
  report({ open: false, w: 0, h: 0, scale: 1, openSeq: 2 });
  assert.deepEqual(sent[2], { action: "spirit_size", w: 0, h: 0, scale: 1 }, "closed: the scale alone");
  report({ open: true, w: 0, h: 0, scale: 1, openSeq: 2 });
  assert.equal(sent.length, 3, "an unmeasured open bubble is not reported");
  report({ open: false, w: 0, h: 0, scale: 1.5, openSeq: 2 });
  assert.equal(sent.length, 4, "a new pixel ratio is reported");
});

test("audit: a fetched first view never overwrites a newer event", () => {
  const g = makeViewGate();
  assert.equal(g.fromFetch(), true, "no event yet: the fetched view is used");
  const g2 = makeViewGate();
  g2.fromEvent();
  assert.equal(g2.fromFetch(), false, "an event came first: the fetched view is dropped");
});

test("audit: the collapsed bubble carries Pin, the wider search, Link copied, the message and the page's error", () => {
  setStrings("en", tables.en);
  const base = { open: true, trade_link: "x", spirit: { open: true, label: "L", line: "S" } };
  const acts = (d) => walkTree(d).filter((n) => n.action).map((n) => n.action);
  let d = renderBubble(base);
  assert.ok(acts(d).some((a) => a.action === "pin"), "Pin while transient");
  d = renderBubble({ ...base, locked: true });
  assert.ok(!acts(d).some((a) => a.action === "pin"), "no Pin once locked");
  d = renderBubble({ ...base, offer_available: true });
  assert.deepEqual(acts(d)[0], { action: "search_as", status: "available" });
  d = renderBubble({ ...base, link_copied: true, message: "busy" }, "refused");
  const tx = texts(d);
  assert.ok(tx.includes(tables.en["note.link_copied"]));
  assert.ok(tx.includes("busy"));
  assert.equal(tx[tx.length - 1], "refused", "the page's error, inside the bubble, last");
  const det = view("spirit.en.details");
  const ex = renderBubble(det, "refused");
  assert.equal(texts(ex).at(-1), "refused", "in Details too");
});

test("audit: Enter in a typed bound commits it, then searches once the commit answered; no second change on blur", async () => {
  const doc = new FakeDocument();
  const root = doc.createElement("div");
  const order = [];
  let answer;
  const d = { tag: "input", cls: "bound min", type: "number", step: 1, value: 3, bound: { index: 0, which: "min", other: null }, children: [] };
  mount(doc, root, d, (a) => {
    order.push(a.action);
    return new Promise((r) => (answer = r));
  });
  const input = root.children[0];
  input.value = "50";
  const panelKey = (k) => (k === "Enter" ? { action: "search" } : k === "Escape" ? { action: "escape" } : null);
  let prevented = false;
  const acted = onPanelKey({ key: "Enter", target: input, preventDefault: () => (prevented = true) }, panelKey, (a) => order.push(a.action));
  assert.equal(acted, true);
  assert.ok(prevented);
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(order, ["set_bound"], "the search waits for the commit's answer");
  answer();
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(order, ["set_bound", "search"]);
  // the native change on blur with the same value sends nothing again
  input.dispatch("change");
  assert.deepEqual(order, ["set_bound", "search"]);
  assert.equal(onPanelKey({ key: "a", target: input, preventDefault() {} }, panelKey, () => order.push("x")), false);
  assert.deepEqual(order, ["set_bound", "search"]);
});

test("audit: a focused bound keeps what was typed and its focus across a re-render of the same bubble only", () => {
  const doc = new FakeDocument();
  const root = doc.createElement("div");
  const desc = (v) => ({ tag: "div", children: [{ tag: "input", cls: "bound min", type: "number", step: 1, value: v, bound: { index: 2, which: "min", other: null }, children: [] }] });
  mount(doc, root, desc(3), () => {}, 1);
  const first = root.children[0].children[0];
  first.focus();
  first.value = "4";
  mount(doc, root, desc(3), () => {}, 1);
  const again = root.children[0].children[0];
  assert.notEqual(again, first, "a new element");
  assert.equal(again.value, "4", "the typed value stays");
  assert.equal(doc.activeElement, again, "and the focus");
  // a new bubble (another generation): its own value
  again.value = "5";
  mount(doc, root, desc(9), () => {}, 2);
  assert.equal(root.children[0].children[0].value, "9");
  // nothing focused: the rendered value
  doc.activeElement = null;
  mount(doc, root, desc(7), () => {}, 2);
  assert.equal(root.children[0].children[0].value, "7");
});

test("audit: the spirit's settings rows only where the spirit presents", () => {
  setStrings("en", tables.en);
  const values = { spirit_anchor: "rm", spirit_motion: "calm", spirit_linger_s: 6, realm: "intl" };
  const has = (s) => texts(renderSettings(s, null, "", {})).includes(tables.en["set.spirit_anchor"]);
  assert.equal(has({ values, spirit_capable: true }), true);
  assert.equal(has({ values, spirit_capable: false }), false, "window mode and macOS");
  assert.equal(has({ values }), true, "unknown (the localhost page): shown");
});

test("holdings: the priced total and the rows only Details shows, as text, no Report", () => {
  setStrings("en", tables.en);
  const v = {
    spirit: {
      open: true,
      label: "L",
      line: "S",
      reward: {
        rows: [{ text: "3x 符文合金", value: "600 exalted", best: true }],
        occluded: null,
        total: "Priced total: about 918 exalted",
        more: "5 more rows in Details.",
      },
    },
  };
  const b = renderBubble(v, null);
  const t = texts(b);
  assert.ok(t.includes("Priced total: about 918 exalted"));
  assert.ok(t.includes("5 more rows in Details."));
  assert.ok(walkTree(b).some((n) => n.cls === "reward-total"));
  assert.ok(!walkTree(b).some((n) => n.action && n.action.action === "report"));
  // a Remnant list has neither
  v.spirit.reward = { rows: [], occluded: null, total: null, more: null };
  assert.ok(!walkTree(renderBubble(v, null)).some((n) => n.cls === "reward-total"));
});

test("RP4: the reward list's rows in screen order, the highest in bold, no Report", () => {
  for (const lang of LANGS) {
    setStrings(lang, tables[lang]);
    const v = {
      spirit: {
        open: true,
        label: "L",
        line: "S",
        reward: {
          rows: [
            { text: "1x 氣旋合金", value: "572", best: true },
            { text: "3x 點金石", value: "0.6", best: false },
          ],
          occluded: "O",
        },
      },
    };
    const b = renderBubble(v, null);
    const nodes = walkTree(b);
    const rows = nodes.filter((n) => typeof n.cls === "string" && /^reward-row( |$)/.test(n.cls));
    assert.equal(rows.length, 2);
    assert.equal(rows[0].cls, "reward-row best");
    assert.equal(rows[1].cls, "reward-row");
    const t = texts(b);
    assert.ok(t.indexOf("1x 氣旋合金") < t.indexOf("3x 點金石"), "screen order");
    assert.ok(t.includes("O"), "the occluded note");
    const actions = nodes.filter((n) => n.action).map((n) => n.action.action);
    assert.ok(!actions.includes("report") && actions.includes("close") && actions.includes("spirit_details"));
    // mounted as text nodes only
    const doc = new FakeDocument();
    const root = doc.createElement("div");
    mount(doc, root, b, () => {});
    assert.ok(doc.textNodes.some((x) => x.includes("氣旋合金")));
  }
  // without a reward list the item bubble keeps Report
  const plain = renderBubble({ spirit: { open: true, label: "L", line: "S" } }, null);
  assert.ok(walkTree(plain).some((n) => n.action && n.action.action === "report"));
});
