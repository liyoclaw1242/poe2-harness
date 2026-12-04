// The spirit's page (docs/research/2026-12-04-appraiser-spirit.md, S-B and S-C), pure
// presentation: the view's `spirit` part to class names and a description of the bubble. The
// sentence and the label arrive rendered from Rust; nothing is computed here. Details is the
// panel's own render(view), unchanged (SP7).
import { render } from "./render.js";
import { S } from "./strings.js";

/** The motes drawn in spirit.html; all of them animate in `calm` (S-B). */
export const MOTES = 30;
const ANCHORS = ["tl", "tr", "bl", "br", "rm"];
const LOOKS = ["idle", "busy", "attention"];
const MOTIONS = ["calm", "off"];
const pick = (v, list, fallback) => (list.includes(v) ? v : fallback);

const t = (text) => ({ text: String(text) });
const el = (tag, cls, children = [], extra = {}) => ({ tag, cls, children, ...extra });
const button = (labelKey, action, extra = {}) => el("button", `btn ${action}`, [t(S(labelKey))], { action: { action, ...extra } });

/** The stage's classes: anchor (layout direction), motion, and the pause. */
export function stageClasses(sp) {
  const s = sp || {};
  const cls = ["stage", `anchor-${pick(s.anchor, ANCHORS, "rm")}`, `motion-${pick(s.motion, MOTIONS, "calm")}`];
  if (s.paused) cls.push("paused");
  return cls.join(" ");
}

/** The spirit's classes: its look. */
export function spiritClasses(sp) {
  return `spirit look-${pick((sp || {}).look, LOOKS, "idle")}`;
}

/**
 * The bubble's full size in CSS pixels: its whole content height plus its borders, even while
 * the current (smaller) window cuts it; Rust clamps the window to the work area.
 */
export function measureBubble(el) {
  const borders = Math.max(0, el.offsetHeight - el.clientHeight);
  return { w: el.offsetWidth, h: el.scrollHeight + borders };
}

/** The bubble: the state label, one sentence, the actions; Details adds the whole panel. */
export function renderBubble(view) {
  const sp = view && view.spirit;
  if (!sp || !sp.open) return null;
  const kids = [el("p", "state-label", [t(sp.label)]), el("p", "line", [t(sp.line)])];
  if (sp.expanded) {
    kids.push(el("div", "buttons", [button("spirit.btn.less", "spirit_details", { open: false })]));
    kids.push(el("div", "details", [render(view)]));
    return el("div", "bubble-body expanded", kids);
  }
  const actions = [];
  if (view.press_search && !view.search_disabled && !view.need_league && !view.open_site) actions.push(button("btn.search", "search"));
  if (!view.need_league && !view.open_site && view.trade_link) actions.push(button("btn.trade", "trade"), button("cl.copy_link", "copy_link"));
  actions.push(button("spirit.btn.details", "spirit_details", { open: true }), button("btn.report", "report"), button("btn.close", "close"));
  kids.push(el("div", "buttons", actions));
  return el("div", "bubble-body", kids);
}
