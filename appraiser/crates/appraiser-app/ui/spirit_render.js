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

/**
 * The bubble: the state label, one sentence, the actions; Details adds the whole panel. The
 * collapsed bubble also carries Pin, the one wider search an empty result offers, "Link copied."
 * and the app's message (copy busy or failed), so none of them needs a trip into Details; `error`
 * is the page's own last error (an action refused), shown inside the bubble (the window's shape
 * draws nothing outside it).
 */
export function renderBubble(view, error) {
  const sp = view && view.spirit;
  if (!sp || !sp.open) return null;
  const kids = [el("p", "state-label", [t(sp.label)]), el("p", "line", [t(sp.line)])];
  const tail = error ? [el("p", "status error", [t(error)])] : [];
  if (sp.expanded) {
    kids.push(el("div", "buttons", [button("spirit.btn.less", "spirit_details", { open: false })]));
    kids.push(el("div", "details", [render(view)]));
    return el("div", "bubble-body expanded", [...kids, ...tail]);
  }
  // the Remnant reward list (rows in screen order) or the holdings list (by total), the highest
  // total in bold
  const reward = sp.reward;
  if (reward && Array.isArray(reward.rows)) {
    kids.push(
      el(
        "ol",
        "reward-rows",
        reward.rows.map((r) =>
          el("li", r.best ? "reward-row best" : "reward-row", [
            el("span", "reward-name", [t(r.text)]),
            el("span", "reward-value", [t(r.value)]),
          ]),
        ),
      ),
    );
    // the holdings list: its priced total, and how many rows only Details shows
    if (reward.total) kids.push(el("p", "reward-total", [t(reward.total)]));
    if (reward.more) kids.push(el("p", "note", [t(reward.more)]));
    if (reward.occluded) kids.push(el("p", "note", [t(reward.occluded)]));
  }
  if (view.message) kids.push(el("p", "error", [t(view.message)]));
  if (view.link_copied) kids.push(el("p", "note", [t(S("note.link_copied"))]));
  const actions = [];
  if (view.offer_available) actions.push(button("lt.search_available", "search_as", { status: "available" }));
  if (view.press_search && !view.search_disabled && !view.need_league && !view.open_site) actions.push(button("btn.search", "search"));
  if (!view.need_league && !view.open_site && view.trade_link) actions.push(button("btn.trade", "trade"), button("cl.copy_link", "copy_link"));
  if (!view.locked) actions.push(button("btn.pin", "pin"));
  actions.push(button("spirit.btn.details", "spirit_details", { open: true }));
  if (!reward) actions.push(button("btn.report", "report"));
  actions.push(button("btn.close", "close"));
  kids.push(el("div", "buttons", actions));
  return el("div", "bubble-body", [...kids, ...tail]);
}

/**
 * Decides when the page reports the bubble's size (`spirit_size`): on a change of size or pixel
 * ratio, and for every new bubble (`open_seq`) even at the last one's size, so Rust never keeps
 * a stale height for a replaced bubble (2026-12-04 audit). `send` gets the action.
 */
export function makeReporter(send) {
  let lastKey = "";
  let lastSeq = null;
  return function report({ open, w, h, scale, openSeq }) {
    if (openSeq !== undefined && openSeq !== lastSeq) {
      lastSeq = openSeq;
      lastKey = "";
    }
    const ow = open ? w : 0;
    const oh = open ? h : 0;
    if (open && (ow === 0 || oh === 0)) return false;
    const key = `${ow}x${oh}@${scale}`;
    if (key === lastKey) return false;
    lastKey = key;
    send({ action: "spirit_size", w: ow, h: oh, scale });
    return true;
  };
}

/**
 * The first view is fetched while `view` events may already arrive: a fetched view is used only
 * when no event came first, so an older view never overwrites a newer one (audit).
 */
export function makeViewGate() {
  let evented = false;
  return {
    fromEvent() {
      evented = true;
      return true;
    },
    fromFetch() {
      return !evented;
    },
  };
}
