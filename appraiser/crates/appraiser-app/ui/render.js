// Pure presentation: a view-model (from Rust) to a description of elements. No bounds, prices
// or selections are computed here (UI1); every string arrives as text, never as markup (UI3).

const t = (text) => ({ text: String(text) });
const el = (tag, cls, children = [], extra = {}) => ({ tag, cls, children, ...extra });

function list(title, lines) {
  if (!lines || lines.length === 0) return [];
  return [
    el("h2", "section", [t(title)]),
    el("ul", "lines", lines.map((l) => el("li", "", [t(l)]))),
  ];
}

function boundInput(row, which) {
  const value = row[which];
  const other = which === "min" ? row.max : row.min;
  return el("input", `bound ${which}`, [], {
    type: "number",
    value: value === null || value === undefined ? "" : value,
    step: row.step,
    title: which,
    bound: { index: row.index, which, other: other === undefined ? null : other },
  });
}

function rowView(row) {
  const children = [
    el("input", "check", [], {
      type: "checkbox",
      checked: !!row.checked,
      action: { action: "toggle", index: row.index },
    }),
    el("span", "text", [t(row.text)]),
    boundInput(row, "min"),
    boundInput(row, "max"),
  ];
  if (row.tier) children.push(el("span", "tier", [t(row.tier)]));
  return el("div", row.checked ? "row on" : "row", children);
}

function button(label, action) {
  return el("button", `btn ${action}`, [t(label)], { action: { action } });
}

/** The panel. */
export function render(view) {
  const out = [];
  if (!view || !view.open) {
    out.push(el("p", "idle", [t("No item. Press the hotkey over an item, or use Paste an item… in the tray menu.")]));
    for (const n of (view && view.notes) || []) out.push(el("p", "note", [t(n)]));
    return el("div", "panel", out);
  }
  out.push(el("h1", "header", [t(view.header)]));
  out.push(el("p", "meta", [t(view.realm + (view.language ? " · " + view.language : ""))]));
  if (view.error) out.push(el("p", "error", [t(view.error)]));
  if (view.rate) out.push(el("p", "rate", [t(view.rate)]));
  out.push(...list("Totals", (view.pseudo || []).map((p) => p.text)));
  if (view.rows.length > 0) {
    out.push(el("h2", "section", [t("Modifiers")]));
    out.push(el("div", "rows", view.rows.map(rowView)));
  }
  out.push(...list("Counted in totals", view.absorbed));
  out.push(...list("Not matched (never filtered)", view.unmatched));
  for (const p of view.prices || []) {
    out.push(el("div", `price ${p.kind}`, [el("h2", "section", [t(p.title)]), ...p.lines.map((l) => el("p", "", [t(l)]))]));
  }
  out.push(...list("Notes", view.notes));
  out.push(
    el("div", "buttons", [
      button("Search", "search"),
      button("Trade", "trade"),
      button("Report", "report"),
      button("Close", "close"),
    ]),
  );
  return el("div", "panel", out);
}

/** The settings window: current values and the file's path (read only in this phase). */
export function renderSettings(s) {
  const lines = Object.entries((s && s.values) || {}).map(
    ([k, v]) => `${k}: ${typeof v === "string" ? v : JSON.stringify(v)}`,
  );
  return el("div", "settings", [
    el("h1", "header", [t("Settings")]),
    el("p", "", [t("Edit this file and restart the app to change them:")]),
    el("p", "path", [t((s && s.path) || "")]),
    ...list("Current values", lines),
    ...list("Leagues", (s && s.leagues) || []),
    ...list("Notes", (s && s.notes) || []),
  ]);
}
