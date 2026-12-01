// Pure presentation: view-models (from Rust) to descriptions of elements. No bounds, prices or
// selections are computed here (UI1); every string arrives as text, never as markup (UI3).

const t = (text) => ({ text: String(text) });
const el = (tag, cls, children = [], extra = {}) => ({ tag, cls, children, ...extra });

function list(title, lines) {
  if (!lines || lines.length === 0) return [];
  return [el("h2", "section", [t(title)]), el("ul", "lines", lines.map((l) => el("li", "", [t(l)])))];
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
    el("input", "check", [], { type: "checkbox", checked: !!row.checked, action: { action: "toggle", index: row.index } }),
    el("span", "text", [t(row.text)]),
    boundInput(row, "min"),
    boundInput(row, "max"),
  ];
  if (row.tier) children.push(el("span", "tier", [t(row.tier)]));
  return el("div", row.checked ? "row on" : "row", children);
}

function button(label, action, extra = {}) {
  return el("button", `btn ${action}`, [t(label)], { action: { action, ...extra } });
}

/** The panel. */
export function render(view) {
  const out = [];
  if (!view || !view.open) {
    if (view && view.message) out.push(el("p", "error", [t(view.message)]));
    out.push(el("p", "idle", [t("No item. Press the hotkey over an item, or use Paste an item… in the tray menu.")]));
    for (const n of (view && view.notes) || []) out.push(el("p", "note", [t(n)]));
    return el("div", "panel", out);
  }
  const top = [el("h1", "header", [t(view.header)], { drag: !!view.locked })];
  if (!view.locked) top.push(button("Pin", "pin"));
  if (view.focused) top.push(button("Back to game", "focus_game"));
  out.push(el("div", "top", top));
  out.push(el("p", "meta", [t(view.realm + (view.language ? " · " + view.language : ""))]));
  if (view.error) out.push(el("p", "error", [t(view.error)]));
  if (view.message) out.push(el("p", "error", [t(view.message)]));
  // B1-3: the league step from the panel itself
  if (view.need_league) {
    const leagues = view.need_league.leagues || [];
    if (leagues.length === 0) {
      out.push(el("div", "buttons", [button("Get the league list", "refresh_leagues")]));
    } else {
      out.push(el("h2", "section", [t("League")]));
      out.push(el("div", "buttons", leagues.map((l) => el("button", "btn league", [t(l)], { action: { action: "set_league", league: l } }))));
    }
  }
  // B2-2, B2-3: the Traditional Chinese lists
  if (view.need_zh_data) {
    out.push(el("div", "buttons", [button("Download them now", "refresh_data", { realm: "tw" })]));
  }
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
  const controls = [button("Search", "search")];
  if (!view.need_league) controls.push(button("Trade", "trade"));
  controls.push(button("Report", "report"), button("Close", "close"));
  out.push(el("div", "buttons", controls));
  return el("div", "panel", out);
}

/** Keys in a focused panel (FT4, FT2): Enter searches, Esc closes. */
export function panelKey(key) {
  if (key === "Enter") return { action: "search" };
  if (key === "Escape") return { action: "close" };
  return null;
}

/** The floating menu's entries, in order (FM2). */
export const MENU_ENTRIES = [
  ["Paste an item…", "open_paste"],
  ["Settings…", "open_settings"],
  ["Log", "open_log"],
  ["Refresh leagues", "refresh_leagues"],
];

/** Up, Down, Enter and Esc in the menu (FM5). */
export function menuKey(index, count, key) {
  if (key === "ArrowDown") return { index: (index + 1) % count };
  if (key === "ArrowUp") return { index: (index - 1 + count) % count };
  if (key === "Enter") return { index, activate: true };
  if (key === "Escape") return { index, close: true };
  return { index };
}

/** The floating menu (FM2). */
export function renderMenu(menu, selected) {
  const leagues = (menu && menu.leagues) || [];
  const chooser = el(
    "select",
    "league",
    leagues.map((l) => el("option", "", [t(l)], { value: l })),
    { value: (menu && menu.league) || "", field: "league" },
  );
  return el("div", "menu", [
    el("p", "menu-league", [t("League")]),
    chooser,
    el("p", "rate", [t((menu && menu.rate_state) || "")]),
    el("p", "divine", [t((menu && menu.rate) || "")]),
    el(
      "ul",
      "entries",
      MENU_ENTRIES.map(([label, action], i) =>
        el("li", i === selected ? "entry selected" : "entry", [button(label, action)]),
      ),
    ),
  ]);
}

/** The log window's text (LG3): one read-only text area the user can select and copy. */
export function renderLog(lines) {
  return el("textarea", "log", [t((lines || []).join("\n"))], { readonly: true });
}

/** Fields of a settings patch that differ from the original (RB). */
export function formPatch(original, edited) {
  const patch = {};
  for (const [k, v] of Object.entries(edited)) {
    if (JSON.stringify(v) !== JSON.stringify(original[k])) patch[k] = v;
  }
  return patch;
}

const SELECTS = {
  realm: ["intl", "tw"],
  status: ["securable", "available", "onlineleague", "online", "any"],
  exchange_status: ["any", "online", "onlineleague"],
  copy_mode: ["plain", "advanced"],
  panel_mode: ["overlay", "window"],
  log_level: ["errors", "normal", "verbose"],
};
const NUMBERS = {
  tolerance: [0, 100],
  font_size: [10, 24],
  panel_width: [320, 720],
  background_brightness: [20, 100],
  panel_opacity: [40, 100],
};
const BOOLS = ["pseudo", "background", "localhost"];
const HOTKEYS = ["hotkey", "locked_hotkey", "focus_hotkey"];

function fieldRow(label, name, control, restart) {
  const kids = [el("label", "field-label", [t(label)]), control];
  if (restart) kids.push(el("span", "restart", [t("takes effect after a restart")]));
  return el("div", "field", kids);
}

function select(name, options, value) {
  return el("select", "", options.map((o) => el("option", "", [t(o)], { value: o })), { value, field: name });
}

/** The settings form (RB): values, the stored leagues, restart notes. */
export function renderSettings(s, edited, status) {
  const v = edited || (s && s.values) || {};
  const restartFields = (s && s.restart_fields) || [];
  const rows = [];
  const restart = (n) => restartFields.includes(n);
  for (const [name, options] of Object.entries(SELECTS)) {
    rows.push(fieldRow(name.replace("_", " "), name, select(name, options, v[name]), restart(name)));
  }
  const realm = v.realm || "intl";
  const stored = ((s && s.leagues_by_realm) || {})[realm] || [];
  const league = ((v.leagues || {})[realm]) || "";
  rows.push(fieldRow(`league (${realm})`, "league", select("league", ["", ...stored], league), false));
  rows.push(fieldRow("theme", "theme", select("theme", (s && s.themes) || ["dark"], v.theme), false));
  rows.push(fieldRow("accent", "accent", el("input", "text", [], { type: "text", value: v.accent || "", field: "accent" }), false));
  for (const [name, [lo, hi]] of Object.entries(NUMBERS)) {
    rows.push(
      fieldRow(name.replace("_", " "), name, el("input", "num", [], { type: "number", value: v[name], step: 1, min: lo, max: hi, field: name }), false),
    );
  }
  for (const name of BOOLS) {
    rows.push(fieldRow(name, name, el("input", "check", [], { type: "checkbox", checked: !!v[name], field: name }), restart(name)));
  }
  const warnings = (s && s.warnings) || {};
  for (const name of HOTKEYS) {
    const kids = [t(v[name] || "(off)"), button("Press keys", "capture", { field: name })];
    // B5-3: a word next to a chord on a key the game often binds
    if (warnings[name]) kids.push(el("span", "warning", [t(warnings[name])]));
    rows.push(fieldRow(name.replace("_", " "), name, el("span", "chord", kids), false));
  }
  const pending = (s && s.restart_pending) || [];
  // B1-4, B5-4: the first start names the hotkeys and the league step
  const welcome = s && s.first_launch
    ? [
        el("p", "welcome", [
          t(
            `First start: the price-check hotkey is ${v.hotkey}, the locked panel ${v.locked_hotkey}, the focus toggle and menu ${v.focus_hotkey || "(off)"}. ` +
              "Press Refresh leagues, choose a league below, press Save, then price check an item.",
          ),
        ]),
      ]
    : [];
  return el("div", "settings", [
    el("h1", "header", [t("Settings")]),
    ...welcome,
    el("p", "path", [t((s && s.path) || "")]),
    el("p", "", [t("Background: put background.png, .jpg or .webp (at most 2 MB) into this folder; open it from the tray menu.")]),
    ...rows,
    el("div", "buttons", [button("Save", "save"), button("Refresh leagues", "refresh_leagues"), button("Open the settings page in the browser", "localhost_start"), button("Stop the settings page", "localhost_stop")]),
    el("p", "status", [t(status || "")]),
    ...list("Waiting for a restart", pending),
    ...list("Notes", (s && s.notes) || []),
  ]);
}
