// Turns a description from render.js into DOM nodes and wires controls to actions. Text only
// ever reaches the page through createTextNode (UI3); appearance only through setProperty on
// fixed custom-property names (RA2).

const THEMES = ["dark", "light", "slate", "sand"];

/** C2: which collapsible blocks the user opened, kept across re-renders. */
const openDetails = new Map();

function build(doc, d, onAction) {
  if (typeof d.text === "string") return doc.createTextNode(d.text);
  const e = doc.createElement(d.tag);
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
    e.addEventListener("change", () => {
      const v = Number(String(e.value).trim());
      if (String(e.value).trim() === "" || !Number.isFinite(v)) return;
      onAction({ action: "set_filter_bound", name, min: v });
    });
  }
  if (d.choose) {
    // a closed-set choice in the panel: the chosen option's value goes back as one act tag
    const c = d.choose;
    e.addEventListener("change", () => onAction({ action: c.action, [c.key]: String(e.value) }));
  }
  if (d.bound) {
    const b = d.bound;
    e.addEventListener("change", () => {
      const raw = String(e.value).trim();
      const v = raw === "" ? null : Number(raw);
      if (v !== null && !Number.isFinite(v)) return;
      const min = b.which === "min" ? v : b.other;
      const max = b.which === "max" ? v : b.other;
      onAction({ action: "set_bound", index: b.index, min, max });
    });
  }
  if (d.field) {
    e.addEventListener("change", () => {
      let value = e.value;
      if (d.type === "checkbox") value = !!e.checked;
      else if (d.type === "number") value = String(e.value).trim() === "" ? null : Number(e.value);
      onAction({ action: "field", name: d.field, value });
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

/** Replaces the content of `root` with the description. */
export function mount(doc, root, desc, onAction) {
  root.replaceChildren(build(doc, desc, onAction));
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
