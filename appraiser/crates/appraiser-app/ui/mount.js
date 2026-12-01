// Turns a description from render.js into DOM nodes and wires controls to actions. Text only
// ever reaches the page through createTextNode (UI3).

function build(doc, d, onAction) {
  if (typeof d.text === "string") return doc.createTextNode(d.text);
  const e = doc.createElement(d.tag);
  if (d.cls) e.className = d.cls;
  if (d.title) e.setAttribute("title", d.title);
  if (d.tag === "input") {
    e.setAttribute("type", d.type);
    if (d.type === "checkbox") e.checked = !!d.checked;
    if (d.type === "number") {
      e.setAttribute("step", String(d.step));
      e.value = String(d.value);
    }
  }
  if (d.action) {
    const event = d.tag === "input" ? "change" : "click";
    e.addEventListener(event, () => onAction({ ...d.action }));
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
  for (const c of d.children || []) e.appendChild(build(doc, c, onAction));
  return e;
}

/** Replaces the content of `root` with the description. */
export function mount(doc, root, desc, onAction) {
  root.replaceChildren(build(doc, desc, onAction));
}
