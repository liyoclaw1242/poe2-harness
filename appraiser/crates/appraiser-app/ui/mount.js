// Turns a description from render.js into DOM nodes and wires controls to actions. Text only
// ever reaches the page through createTextNode (UI3); appearance only through setProperty on
// fixed custom-property names (RA2).

const THEMES = ["dark", "light", "slate", "sand"];

/** C2: which collapsible blocks the user opened, kept across re-renders. */
const openDetails = new Map();

/** A typed control's identity across re-renders (a bound, a filter minimum, a settings field). */
function keyOf(d) {
  if (d.bound) return `bound-${d.bound.index}-${d.bound.which}`;
  if (d.filterBound) return `fbound-${d.filterBound}`;
  if (d.field) return `field-${d.field}`;
  return null;
}

function build(doc, d, onAction) {
  if (typeof d.text === "string") return doc.createTextNode(d.text);
  const e = doc.createElement(d.tag);
  const key = d.tag === "input" ? keyOf(d) : null;
  if (key) e.mountKey = key;
  if (d.cls) e.className = d.cls;
  if (d.title) e.setAttribute("title", d.title);
  if (d.readonly) e.setAttribute("readonly", "readonly");
  if (d.disabled) e.setAttribute("disabled", "disabled");
  if (d.tag === "input") {
    e.setAttribute("type", d.type);
    if (d.type === "checkbox") e.checked = !!d.checked;
    if (d.type === "number") {
      e.setAttribute("step", String(d.step));
      if (d.min !== undefined) e.setAttribute("min", String(d.min));
      if (d.max !== undefined) e.setAttribute("max", String(d.max));
    }
    if (d.type === "file") e.setAttribute("accept", d.accept);
    else if (d.type !== "checkbox") e.value = d.value === undefined || d.value === null ? "" : String(d.value);
  }
  if (d.tag === "option") e.value = String(d.value);
  if (d.action) {
    const event = d.tag === "input" ? "change" : "click";
    e.addEventListener(event, () => onAction({ ...d.action }));
  }
  if (d.tag === "details") {
    // C2: open while something is ticked, or while the user keeps it open (page-side state)
    const key = d.cls || "details";
    const open = !!d.open || openDetails.get(key) === true;
    e.open = open;
    if (open) e.setAttribute("open", "open");
    e.addEventListener("toggle", () => openDetails.set(key, !!e.open));
  }
  if (d.filterBound) {
    // round 3: an item filter's minimum, a number only (C1 checks its range)
    const name = d.filterBound;
    committing(e, () => {
      const v = Number(String(e.value).trim());
      if (String(e.value).trim() === "" || !Number.isFinite(v)) return undefined;
      return onAction({ action: "set_filter_bound", name, min: v });
    });
  }
  if (d.choose) {
    // a closed-set choice in the panel: the chosen option's value goes back as one act tag
    const c = d.choose;
    e.addEventListener("change", () => onAction({ action: c.action, [c.key]: String(e.value) }));
  }
  if (d.bound) {
    const b = d.bound;
    committing(e, () => {
      const raw = String(e.value).trim();
      const v = raw === "" ? null : Number(raw);
      if (v !== null && !Number.isFinite(v)) return undefined;
      const min = b.which === "min" ? v : b.other;
      const max = b.which === "max" ? v : b.other;
      return onAction({ action: "set_bound", index: b.index, min, max });
    });
  }
  if (d.field && d.type === "checkbox") {
    e.addEventListener("change", () => onAction({ action: "field", name: d.field, value: !!e.checked }));
  } else if (d.field) {
    committing(e, () => {
      let value = e.value;
      if (d.type === "number") value = String(e.value).trim() === "" ? null : Number(e.value);
      return onAction({ action: "field", name: d.field, value });
    });
  }
  if (d.upload) {
    // the chosen file's bytes as base64; never its path or name
    e.addEventListener("change", () => {
      const f = e.files && e.files[0];
      if (!f) return;
      const r = new FileReader();
      r.addEventListener("load", () => {
        const url = String(r.result);
        onAction({ action: "upload_background", data_b64: url.slice(url.indexOf(",") + 1) });
      });
      r.readAsDataURL(f);
    });
  }
  if (d.drag) {
    e.addEventListener("mousedown", (ev) => onAction({ action: "drag_start", x: ev.screenX, y: ev.screenY }));
  }
  for (const c of d.children || []) e.appendChild(build(doc, c, onAction));
  if (d.tag === "select") e.value = d.value === undefined || d.value === null ? "" : String(d.value);
  return e;
}

/**
 * A typed control's commit: on its change event, and from Enter (`onPanelKey`) before the key's
 * action. A value already committed is not sent again (the native change on blur after Enter).
 * Returns what `send` returns (the action's promise), so the key's action can wait for it.
 */
function committing(e, send) {
  let last = null;
  const commit = () => {
    const v = String(e.value);
    if (v === last) return undefined;
    last = v;
    return send();
  };
  e.mountCommit = commit;
  e.addEventListener("change", commit);
}

function within(root, n) {
  for (let x = n; x; x = x.parentNode || x.parent) if (x === root) return true;
  return false;
}

function findKey(n, key) {
  if (n.mountKey === key) return n;
  for (const c of n.children || []) {
    const f = findKey(c, key);
    if (f) return f;
  }
  return null;
}

/**
 * Replaces the content of `root` with the description. A typed control that has keyboard focus
 * keeps what the user typed and its focus across the re-render (a countdown or a pause flag
 * re-renders while a bound is being typed: 2026-12-04 audit), but only within the same
 * generation `gen` (the same bubble or item): a new item starts from its own values.
 */
export function mount(doc, root, desc, onAction, gen) {
  const active = doc.activeElement;
  const same = root.mountGen === gen;
  const keep = same && active && active.mountKey && within(root, active) ? { key: active.mountKey, value: active.value } : null;
  root.mountGen = gen;
  root.replaceChildren(build(doc, desc, onAction));
  if (!keep) return;
  const e = findKey(root, keep.key);
  if (!e) return;
  e.value = keep.value;
  if (typeof e.focus === "function") e.focus();
}

/**
 * The panel's and the bubble's keys (Enter, Escape): inside a typed control only those two act,
 * and Enter commits the typed value first and sends the key's action once that commit's action
 * has answered, so a search runs with the bound just typed (the key's default is prevented,
 * which would otherwise swallow the change). Returns whether the key acted.
 */
export function onPanelKey(ev, panelKey, send) {
  const input = !!(ev.target && String(ev.target.tagName).toUpperCase() === "INPUT");
  if (input && ev.key !== "Enter" && ev.key !== "Escape") return false;
  const a = panelKey(ev.key);
  if (!a) return false;
  ev.preventDefault();
  const commit = input && ev.key === "Enter" && typeof ev.target.mountCommit === "function" ? ev.target.mountCommit() : undefined;
  Promise.resolve(commit)
    .catch(() => {})
    .then(() => send(a));
  return true;
}

const isHex = (v) => typeof v === "string" && /^#[0-9a-fA-F]{6}$/.test(v);
const inRange = (v, lo, hi) => typeof v === "number" && Number.isFinite(v) && v >= lo && v <= hi;
const isImage = (v) => typeof v === "string" && /^data:image\/(png|jpeg|webp);base64,[A-Za-z0-9+/=]+$/.test(v);

/**
 * The spirit's bubble width in CSS pixels, as Rust clamped it to the work area (the spirit spec,
 * code review finding 9); a fixed custom-property name, a range-checked number.
 */
export function applyBubbleWidth(rootEl, w) {
  if (inRange(w, 60, 800)) rootEl.style.setProperty("--bubble-width", `${Math.round(w)}px`);
}

/** Applies validated appearance values to the root element (RA1, RA2). */
export function applyAppearance(rootEl, ap) {
  if (!ap) return;
  if (THEMES.includes(ap.theme)) rootEl.setAttribute("data-theme", ap.theme);
  const set = (k, v) => rootEl.style.setProperty(k, v);
  if (isHex(ap.accent)) set("--accent", ap.accent);
  if (inRange(ap.font_size, 10, 24)) set("--font-size", `${ap.font_size}px`);
  if (inRange(ap.panel_width, 320, 720)) set("--panel-width", `${ap.panel_width}px`);
  if (inRange(ap.background_brightness, 20, 100)) set("--bg-brightness", String(ap.background_brightness / 100));
  if (inRange(ap.panel_opacity, 40, 100)) set("--panel-opacity", String(ap.panel_opacity / 100));
  if (isImage(ap.background)) set("--bg-image", `url("${ap.background}")`);
}
