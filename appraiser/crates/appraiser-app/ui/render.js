// Pure presentation: view-models (from Rust) to descriptions of elements. No bounds, prices or
// selections are computed here (UI1); every string arrives as text, never as markup (UI3); every
// label is looked up in the active table (F1), never written here.
import { S } from "./strings.js";

const t = (text) => ({ text: String(text) });
const el = (tag, cls, children = [], extra = {}) => ({ tag, cls, children, ...extra });

function list(titleKey, lines) {
  if (!lines || lines.length === 0) return [];
  return [el("h2", "section", [t(S(titleKey))]), el("ul", "lines", lines.map((l) => el("li", "", [t(l)])))];
}

function boundInput(row, which) {
  const value = row[which];
  const other = which === "min" ? row.max : row.min;
  return el("input", `bound ${which}`, [], {
    type: "number",
    value: value === null || value === undefined ? "" : value,
    step: row.step,
    title: S(which === "min" ? "label.min" : "label.max"),
    bound: { index: row.index, which, other: other === undefined ? null : other },
  });
}

/** B10-1, B10-2: a row is two lines by structure; the mod key only in a title. */
function rowView(row) {
  const one = el("div", "line1", [
    el("input", "check", [], { type: "checkbox", checked: !!row.checked, action: { action: "toggle", index: row.index } }),
    el("span", "text", [t(row.text)]),
    boundInput(row, "min"),
    boundInput(row, "max"),
  ]);
  const two = el("div", "line2", row.tier_label ? [el("span", "tier", [t(row.tier_label)], { title: row.tier_title || "" })] : []);
  return el("div", row.checked ? "row on" : "row", [one, two]);
}

function button(labelKey, action, extra = {}) {
  return el("button", action === "search" ? "btn search primary" : `btn ${action}`, [t(S(labelKey))], { action: { action, ...extra } });
}

/** Option labels, written out so every key is visibly used (F1-5). */
const UNIT_LABELS = { chaos: "unit.chaos", exalted: "unit.exalted", divine: "unit.divine" };

function unitToggle(view) {
  const current = view.display_currency || "exalted";
  return el(
    "div",
    "segmented",
    Object.entries(UNIT_LABELS).map(([u, k]) =>
      el("button", u === current ? "seg on" : "seg", [t(S(k))], { action: { action: "set_display_currency", currency: u } }),
    ),
    { title: S("label.display_currency") },
  );
}

/** One closed-set choice of the Search options block (LT1, RR3, PC2): label, then a select. */
function choice(c, action, key) {
  return el("label", "opt", [
    el("span", "opt-label", [t(c.label)]),
    el(
      "select",
      "opt-select",
      (c.options || []).map((o) => el("option", "", [t(o.label)], { value: o.value })),
      { value: c.value, choose: { action, key } },
    ),
  ]);
}

/** PF1, IL1, CQ2, CQ3: one item-filter row: tick, name, the item's value, and the minimum. */
function filterRow(r) {
  // UD3: a disabled row has no control that could send anything, and says why
  const kids = r.disabled
    ? [el("input", "check", [], { type: "checkbox", checked: false, disabled: true }), el("span", "text", [t(r.label)]), el("span", "fvalue", [t(r.value)])]
    : [
        el("input", "check", [], { type: "checkbox", checked: !!r.on, action: { action: "set_filter", name: r.name, on: !r.on } }),
        el("span", "text", [t(r.label)]),
        el("span", "fvalue", [t(r.value)]),
        el("input", "bound fmin", [], { type: "number", value: r.min, step: r.step, min: r.lo, max: r.hi, title: S("label.min"), filterBound: r.name }),
      ];
  const row = [el("div", "line1", kids)];
  // WP2: the property line as copied, under the filter's own name
  for (const c of r.copied || []) row.push(el("p", "fcopied", [t(c)]));
  if (r.disabled) row.push(el("p", "hint", [t(r.disabled)]));
  if (r.explain) row.push(el("p", "fexplain", [t(r.explain)]));
  if (r.hint) row.push(el("p", "hint", [t(r.hint)]));
  return el("div", "frow", row, { filter: r.name });
}

/** XR2: the expanded listing's detail, site text as text, headings from the tables. */
function detailBlock(d) {
  if (d.no_detail) return el("div", "detail", [el("p", "hint", [t(d.no_detail)])]);
  const kids = (d.head || []).map((h) => el("p", "dhead", [t(h)]));
  if (d.properties_heading) {
    kids.push(el("p", "kind", [t(d.properties_heading)]));
    for (const p of d.properties) kids.push(el("p", "dline", [t(p)]));
  }
  for (const g of d.groups || []) {
    kids.push(el("p", "kind", [t(g.heading)]));
    for (const l of g.lines) {
      const parts = [el("span", "dtext", [t(l.text)])];
      if (l.tier) parts.push(el("span", "tier", [t(l.tier)]));
      if (l.needs) parts.push(el("span", "needs", [t(l.needs)]));
      // XR3: a class and a label, not a colour alone
      if (l.mark) parts.push(el("span", "mark", [t(l.mark)]));
      kids.push(el("p", l.mark ? "dline in-search" : "dline", parts));
    }
  }
  if (d.age) kids.push(el("p", "dage", [t(d.age)]));
  if (d.cut) kids.push(el("p", "hint", [t(d.cut)]));
  return el("div", "detail", kids);
}

/** XR1: the listings block, each listing row with its expand control; one row open at a time. */
function listingsBlock(p, view) {
  const rows = new Map((view.listing_rows || []).map((r) => [r.line, r]));
  const kids = [el("h2", "section", [t(p.title)])];
  if (view.result_status) kids.push(el("p", "searched-as", [t(view.result_status)]));
  if (view.unreadable) kids.push(el("p", "unreadable", [t(view.unreadable)]));
  p.lines.forEach((l, i) => {
    const r = rows.get(i);
    if (!r) {
      kids.push(el("p", "", [t(l)]));
      return;
    }
    const action = r.expanded ? { action: "collapse_listing" } : { action: "expand_listing", index: r.index };
    kids.push(
      el("div", r.expanded ? "lrow open" : "lrow", [
        el("span", "ltext", [t(l)]),
        el("button", "btn expand", [t(S(r.expanded ? "xr.collapse" : "xr.expand"))], { action }),
      ]),
    );
    if (r.expanded && view.detail) kids.push(detailBlock(view.detail));
  });
  // XR6: reading details is easiest on a locked panel
  if (view.lock_hint) kids.push(el("p", "hint", [t(view.lock_hint)]));
  return el("div", "price listings", kids);
}

/** C2: the item filters, one collapsible block; its summary line is all that shows untouched. */
function itemFilters(f) {
  const rows = [el("p", "fheading", [t(f.heading)])];
  for (const r of f.props || []) rows.push(filterRow(r));
  for (const r of [f.ilvl, f.quality, f.sockets]) if (r) rows.push(filterRow(r));
  // WT3, WP2, WT4, UD2: the round-5 rows
  for (const r of [f.map_tier, ...(f.map_props || []), f.uses, ...(f.unrevealed || [])]) if (r) rows.push(filterRow(r));
  if (f.corrupted) rows.push(choice(f.corrupted, "set_corrupted", "value"));
  // WP3: shown as copied, never a control
  if (f.unbound) rows.push(el("div", "unbound", [el("p", "fheading", [t(f.unbound.heading)]), ...f.unbound.lines.map((l) => el("p", "fcopied", [t(l)]))]));
  return el("details", "item-filters", [el("summary", "fsummary", [t(f.summary)]), ...rows], { open: !!f.open });
}

/** V1: the Search options block: every part of the request besides the modifier rows. */
export function searchOptions(s) {
  if (!s) return [];
  const kids = [];
  if (s.status) kids.push(choice(s.status, "set_status", "status"));
  if (s.rarity) kids.push(choice(s.rarity, "set_rarity", "rarity"));
  if (s.price_currency) kids.push(choice(s.price_currency, "set_price_currency", "currency"));
  if (s.base && s.base.disabled) {
    // C2: shown disabled, with its reason
    kids.push(el("label", "opt disabled", [el("input", "check", [], { type: "checkbox", checked: false, disabled: true }), el("span", "text", [t(s.base.text)])]));
    kids.push(el("p", "hint", [t(s.base.disabled)]));
  } else if (s.base) {
    // UC2: search this base type (off by default)
    kids.push(
      el("label", "opt", [
        el("input", "check", [], { type: "checkbox", checked: !!s.base.on, action: { action: "set_base", on: !s.base.on } }),
        el("span", "text", [t(s.base.text)]),
      ]),
    );
  }
  if (s.zh_unique) {
    // B12b U3–U5: the conclusion, and the candidates to change it
    kids.push(el("p", "opt-line zh-unique", [t(s.zh_unique.text)]));
    if ((s.zh_unique.choices || []).length > 0) {
      // U4/U5: the candidates, and "none of these: search by its modifiers" last
      kids.push(el("div", "buttons small", s.zh_unique.choices.map((c) => el("button", c.by_mods ? "btn choose by-mods" : "btn choose", [t(c.text)], { action: { action: "choose_unique", index: c.index } }))));
    }
  }
  if (s.filters) kids.push(itemFilters(s.filters));
  if (s.ilvl && !s.filters) {
    const line = [el("span", "text", [t(s.ilvl.text)])];
    if (s.ilvl.toggle) {
      line.unshift(el("input", "check", [], { type: "checkbox", checked: !!s.ilvl.on, action: { action: "set_ilvl_filter", on: !s.ilvl.on } }));
    }
    kids.push(el("label", "opt", line));
  }
  for (const l of s.lines || []) kids.push(el("p", "opt-line", [t(l)]));
  return [el("h2", "section", [t(s.title)]), el("div", "search-options", kids)];
}

/**
 * Round (s) UP3: a newer release: its line, the notes (text only, collapsed) and three
 * buttons. `act` names the action of each button; nothing here holds a URL.
 */
export function updateStrip(u) {
  if (!u || !u.text) return [];
  const kids = [el("p", "update-line", [t(u.text)])];
  if (u.notes) kids.push(el("details", "update-notes", [el("summary", "", [t(S("update.notes"))]), el("pre", "notes-text", [t(u.notes)])]));
  kids.push(
    el("div", "buttons", [
      button("btn.update_open", "update_open"),
      button("btn.update_skip", "update_skip"),
      button("btn.update_later", "update_later"),
    ]),
  );
  return [el("div", "update", kids)];
}

/**
 * Item compare (phase 2): the section under the prices, filled asynchronously. Every text comes
 * rendered from Rust (numbers formatted, names as PoB gives them); text nodes only (UI3).
 */
export function compareSection(c) {
  if (!c) return [];
  const kids = [el("h2", "section", [t(c.title)])];
  if (c.build) kids.push(el("p", "cmp-build", [t(c.build)]));
  // phase 3a: the main skill measured, automatic or chosen, and the weapon set compared against
  if (c.header) kids.push(el("p", "cmp-header", [t(c.header)]));
  if (c.line) kids.push(el("p", `cmp-line ${c.state || ""}`.trim(), [t(c.line)]));
  if (c.unparsed) kids.push(el("p", "cmp-line unparsed-lines", [t(c.unparsed)]));
  for (const r of c.rows || []) {
    kids.push(el("div", r.error ? "cmp-row error" : "cmp-row", [el("p", "cmp-slot", [t(r.slot)]), ...(r.lines || []).map((l) => el("p", "cmp-value", [t(l)]))]));
  }
  for (const s of c.skipped || []) kids.push(el("p", "cmp-skip", [t(s)]));
  return [el("div", "compare", kids)];
}

/** The panel. */
export function render(view) {
  const out = [];
  if (!view || !view.open) {
    out.push(...updateStrip(view && view.update));
    if (view && view.message) out.push(el("p", "error", [t(view.message)]));
    out.push(el("p", "idle", [t(S("panel.idle"))]));
    for (const n of (view && view.notes) || []) out.push(el("p", "note", [t(n)]));
    return el("div", "panel", out);
  }
  const top = [el("h1", "header", [t(view.header)], { drag: !!view.locked })];
  // B13 S2: Search is the primary control, beside the header, always in view
  // B12a: no Search where the item search would name no item; the reason is shown instead
  if (!view.need_league && !view.open_site && !view.search_disabled) top.push(button("btn.search", "search", {}));
  if (!view.locked) top.push(button("btn.pin", "pin"));
  if (view.focused) top.push(button("btn.back_to_game", "focus_game"));
  out.push(el("div", "top", top));
  out.push(...updateStrip(view.update));
  const realmKey = view.realm === "tw" ? "opt.realm.tw" : "opt.realm.intl";
  out.push(el("p", "meta", [t(S(realmKey))]));
  // B13 S1: an item that waits for Search says so first
  if (view.press_search) out.push(el("p", "press-search", [t(view.press_search)]));
  if (view.search_disabled) out.push(el("p", "hint search-disabled", [t(view.search_disabled)]));
  if (view.error) out.push(el("p", "error", [t(view.error)]));
  // C2: open the league's search page on the trade site
  if (view.open_site) out.push(el("div", "buttons", [button("btn.open_site", "trade")]));
  if (view.message) out.push(el("p", "error", [t(view.message)]));
  // B1-3: the league step from the panel itself
  if (view.need_league) {
    const leagues = view.need_league.leagues || [];
    if (leagues.length === 0) {
      out.push(el("div", "buttons", [button("btn.get_leagues", "refresh_leagues")]));
    } else {
      out.push(el("h2", "section", [t(S("sec.league"))]));
      out.push(el("div", "buttons", leagues.map((l) => el("button", "btn league", [t(l)], { action: { action: "set_league", league: l } }))));
    }
  }
  // B2-2, B2-3: the Traditional Chinese lists
  if (view.need_zh_data) {
    out.push(el("div", "buttons", [button("btn.download_zh", "refresh_data", { realm: "tw" })]));
  }
  if (view.rate) out.push(el("p", "rate", [t(view.rate)]));
  out.push(...searchOptions(view.search));
  out.push(...list("sec.totals", (view.pseudo || []).map((p) => p.text)));
  if (view.rows.length > 0) {
    out.push(el("h2", "section", [t(S("sec.modifiers"))]));
    // SA1: tick every modifier with a trade stat, or none; neither sends a request
    out.push(el("div", "buttons small", [button("sa.select_all", "select_all"), button("sa.clear_all", "clear_all")]));
    out.push(el("div", "rows", view.rows.map(rowView)));
  }
  out.push(...list("sec.absorbed", view.absorbed));
  // UL1: how many lines were understood, above the lines that were not
  if (view.lines_line) out.push(el("p", "lines-count", [t(view.lines_line)]));
  out.push(...list("sec.unmatched", view.unmatched));
  // UL2: the patch-day note, the age of each list, and one button (only when pressed)
  if (view.patch_day) {
    out.push(el("p", "hint patch-day", [t(view.patch_day.text)]));
    out.push(el("ul", "lines ages", (view.patch_day.ages || []).map((a) => el("li", "", [t(a)]))));
    out.push(el("div", "buttons", [button("btn.update_lists", "refresh_data", { realm: view.patch_day.realm })]));
  }
  if ((view.prices || []).length > 0) out.push(unitToggle(view));
  else if (view.press_search) out.push(el("p", "price-placeholder", [t(view.press_search)]));
  for (const p of view.prices || []) {
    if (p.kind === "listings" && (view.listing_rows || []).length > 0) {
      out.push(listingsBlock(p, view));
      continue;
    }
    // LT3: the listing block names the listing type it was searched with
    const head = p.kind === "listings" && view.result_status ? [el("p", "searched-as", [t(view.result_status)])] : [];
    // TD3: entries of the result that could not be read
    if (p.kind === "listings" && view.unreadable) head.push(el("p", "unreadable", [t(view.unreadable)]));
    out.push(el("div", `price ${p.kind}`, [el("h2", "section", [t(p.title)]), ...head, ...p.lines.map((l) => el("p", "", [t(l)]))]));
  }
  // item compare: under the prices
  out.push(...compareSection(view.compare));
  // SC5: three "site changed" answers in a row
  if (view.newer_version) out.push(el("p", "hint", [t(view.newer_version)]));
  // LT2: an empty Instant Buyout result offers one wider search, pressed by the user
  if (view.offer_available) {
    out.push(el("p", "hint", [t(S("lt.empty_securable"))]));
    out.push(el("div", "buttons", [button("lt.search_available", "search_as", { status: "available" })]));
  }
  out.push(...list("sec.notes", view.notes));
  const controls = [];
  // CL3: no league, no link: neither Trade nor Copy link
  if (!view.need_league && !view.open_site) controls.push(button("btn.trade", "trade"), button("cl.copy_link", "copy_link"));
  controls.push(button("btn.report", "report"), button("btn.close", "close"));
  out.push(el("div", "buttons", controls));
  return el("div", "panel", out);
}

/** Keys in a focused panel (FT4, FT2): Enter searches, Esc closes. */
export function panelKey(key) {
  if (key === "Enter") return { action: "search" };
  if (key === "Escape") return { action: "close" };
  return null;
}

/** The floating menu's entries, in order (FM2): label key and action. */
export const MENU_ENTRIES = [
  ["menu.paste", "open_paste"],
  ["menu.settings", "open_settings"],
  ["menu.log", "open_log"],
  ["menu.refresh", "refresh_leagues"],
  ["menu.update_lists", "refresh_data"],
];

/** Up, Down, Enter and Esc in the menu (FM5). */
export function menuKey(index, count, key) {
  if (key === "ArrowDown") return { index: (index + 1) % count };
  if (key === "ArrowUp") return { index: (index - 1 + count) % count };
  if (key === "Enter") return { index, activate: true };
  if (key === "Escape") return { index, close: true };
  return { index };
}

const LANGUAGE_LABELS = { "zh-TW": "opt.ui_language.zh-TW", en: "opt.ui_language.en", auto: "opt.ui_language.auto" };

/** The floating menu (FM2, B8-4, F1-2). */
export function renderMenu(menu, selected) {
  const m = menu || {};
  const opts = m.league_options || [{ value: "" }, ...(m.leagues || []).map((l) => ({ value: l }))];
  const chooser = el(
    "select",
    "league",
    opts.map((o) => el("option", "", [t(optionLabel(o))], { value: o.value })),
    { value: m.league || "", field: "league" },
  );
  const language = el(
    "select",
    "language",
    Object.entries(LANGUAGE_LABELS).map(([v, k]) => el("option", "", [t(S(k))], { value: v })),
    { value: m.ui_language || "zh-TW", field: "ui_language" },
  );
  return el("div", "menu", [
    el("p", "menu-league", [t(S("menu.league"))]),
    chooser,
    el("p", "rate", [t(m.rate_state || "")]),
    el("p", "divine", [t(m.rate || "")]),
    el(
      "ul",
      "entries",
      MENU_ENTRIES.map(([label, action], i) =>
        el("li", i === selected ? "entry selected" : "entry", [
          // UL4: Update the lists is for the current realm
          action === "refresh_data" ? button(label, action, { realm: m.realm || "intl" }) : button(label, action),
        ]),
      ),
    ),
    // UL3: the Data line (no request)
    el("p", "data-line", [t(m.data_line || "")]),
    el("p", "menu-language", [t(S("menu.language"))]),
    language,
  ]);
}

/** The log window's text (LG3): one read-only text area the user can select and copy. */
export function renderLog(lines) {
  return el("textarea", "log", [t((lines || []).join("\n"))], { readonly: true });
}

/** Fields of a settings patch that differ from the original (RB, B8-2). */
export function formPatch(original, edited) {
  const patch = {};
  for (const [k, v] of Object.entries(edited)) {
    if (JSON.stringify(v) !== JSON.stringify(original[k])) patch[k] = v;
  }
  return patch;
}

function optionLabel(o) {
  if (o.value === "") return S("opt.league.none");
  if (o.unstored) return S("set.league_unstored").replace("{league}", o.value);
  return o.value;
}

/** B8-1: the empty choice, the stored list, and the configured league when not in it, marked. */
export function leagueOptions(s, realm, current) {
  const given = ((s && s.league_options) || {})[realm];
  const stored = ((s && s.leagues_by_realm) || {})[realm] || [];
  const opts = given || [{ value: "", unstored: false }, ...stored.map((l) => ({ value: l, unstored: false }))];
  if (current && !opts.some((o) => o.value === current)) opts.push({ value: current, unstored: true });
  return opts.map((o) => ({ ...o, label: optionLabel(o), selected: o.value === (current || "") }));
}

/**
 * Every settings field: its label, help line, and kind; option labels written out so every key
 * is visibly used (F1-5). The help line is the owner's "小下標" under each control.
 */
export const SETTINGS_FIELDS = [
  { name: "ui_language", label: "set.ui_language", help: "help.ui_language", options: LANGUAGE_LABELS },
  { name: "realm", label: "set.realm", help: "help.realm", options: { intl: "opt.realm.intl", tw: "opt.realm.tw" } },
  { name: "league", label: "set.league", help: "help.league", kind: "league" },
  // 0.4.1 R9: the start fetch of the league list, under the league field
  { name: "league_refresh", label: "set.league_refresh", help: "help.league_refresh", kind: "bool" },
  {
    name: "status",
    label: "set.status",
    help: "help.status",
    options: {
      securable: "opt.status.securable",
      available: "opt.status.available",
      onlineleague: "opt.status.onlineleague",
      online: "opt.status.online",
      any: "opt.status.any",
    },
  },
  { name: "auto_search", label: "set.auto_search", help: "help.auto_search", kind: "bool" },
  {
    name: "price_currency",
    label: "set.price_currency",
    help: "help.price_currency",
    options: {
      any: "opt.price_currency.any",
      exalted_divine: "opt.price_currency.exalted_divine",
      exalted: "opt.price_currency.exalted",
      divine: "opt.price_currency.divine",
      chaos: "opt.price_currency.chaos",
    },
  },
  {
    name: "exchange_status",
    label: "set.exchange_status",
    help: "help.exchange_status",
    options: { any: "opt.status.any", online: "opt.status.online", onlineleague: "opt.status.onlineleague" },
  },
  { name: "display_currency", label: "set.display_currency", help: "help.display_currency", options: UNIT_LABELS },
  { name: "tolerance", label: "set.tolerance", help: "help.tolerance", kind: "number", min: 0, max: 100 },
  { name: "pseudo", label: "set.pseudo", help: "help.pseudo", kind: "bool" },
  { name: "copy_mode", label: "set.copy_mode", help: "help.copy_mode", options: { plain: "opt.copy_mode.plain", advanced: "opt.copy_mode.advanced" } },
  { name: "hotkey", label: "set.hotkey", help: "help.hotkey", kind: "hotkey" },
  { name: "locked_hotkey", label: "set.locked_hotkey", help: "help.locked_hotkey", kind: "hotkey" },
  { name: "focus_hotkey", label: "set.focus_hotkey", help: "help.focus_hotkey", kind: "hotkey" },
  // the Remnant reward list (docs/research/2026-12-05-appraiser-remnant-pricing.md)
  { name: "reward_hotkey", label: "set.reward_hotkey", help: "help.reward_hotkey", kind: "hotkey" },
  {
    name: "reward_language",
    label: "set.reward_language",
    help: "help.reward_language",
    options: { auto: "opt.reward_language.auto", en: "opt.reward_language.en", "zh-TW": "opt.reward_language.zh-TW" },
  },
  { name: "panel_mode", label: "set.panel_mode", help: "help.panel_mode", options: { overlay: "opt.panel_mode.overlay", window: "opt.panel_mode.window" } },
  // the spirit (docs/research/2026-12-04-appraiser-spirit.md, S-E)
  {
    name: "spirit_anchor",
    label: "set.spirit_anchor",
    help: "help.spirit_anchor",
    options: { tl: "opt.spirit_anchor.tl", tr: "opt.spirit_anchor.tr", bl: "opt.spirit_anchor.bl", br: "opt.spirit_anchor.br", rm: "opt.spirit_anchor.rm" },
  },
  { name: "spirit_motion", label: "set.spirit_motion", help: "help.spirit_motion", options: { calm: "opt.spirit_motion.calm", off: "opt.spirit_motion.off" } },
  { name: "spirit_linger_s", label: "set.spirit_linger_s", help: "help.spirit_linger_s", kind: "number", min: 0, max: 60 },
  { name: "theme", label: "set.theme", help: "help.theme", options: { dark: "opt.theme.dark", light: "opt.theme.light", slate: "opt.theme.slate", sand: "opt.theme.sand" } },
  { name: "accent", label: "set.accent", help: "help.accent", kind: "text" },
  { name: "font_size", label: "set.font_size", help: "help.font_size", kind: "number", min: 10, max: 24 },
  { name: "panel_width", label: "set.panel_width", help: "help.panel_width", kind: "number", min: 320, max: 720 },
  { name: "panel_opacity", label: "set.panel_opacity", help: "help.panel_opacity", kind: "number", min: 40, max: 100 },
  { name: "background", label: "set.background", help: "help.background", kind: "bool" },
  { name: "background_brightness", label: "set.background_brightness", help: "help.background_brightness", kind: "number", min: 20, max: 100 },
  { name: "background_file", label: "set.background_file", help: "help.background_file", webHelp: "help.background_file_web", kind: "file" },
  { name: "localhost", label: "set.localhost", help: "help.localhost", kind: "bool" },
  { name: "log_level", label: "set.log_level", help: "help.log_level", options: { errors: "opt.log_level.errors", normal: "opt.log_level.normal", verbose: "opt.log_level.verbose" } },
  // item compare phase 3a (edit 8): minutes, a number from a closed list
  {
    name: "engine_idle_minutes",
    label: "set.engine_idle_minutes",
    help: "help.engine_idle_minutes",
    numeric: true,
    options: { 0: "opt.engine_idle.0", 10: "opt.engine_idle.10", 30: "opt.engine_idle.30", 60: "opt.engine_idle.60" },
  },
  // round (s) UP4: with the privacy summary beneath its help line
  { name: "update_check", label: "set.update_check", help: "help.update_check", kind: "bool", extraHelp: "help.privacy" },
];

function control(f, s, v, web) {
  const realm = v.realm || "intl";
  if (f.kind === "league" && s && s.league_typed) {
    // LG2: no stored list, or the last fetch failed: the league typed by hand
    const current = (v.leagues || {})[realm] || "";
    return el("span", "typed", [
      el("span", "label", [t(S("set.league_typed"))]),
      el("input", "text", [], { type: "text", value: current, field: "league" }),
      el("span", "help", [t(S("help.league_typed"))]),
    ]);
  }
  if (f.kind === "league") {
    const current = (v.leagues || {})[realm] || "";
    const opts = leagueOptions(s, realm, current);
    return el("select", "", opts.map((o) => el("option", "", [t(o.label)], { value: o.value })), { value: current, field: "league" });
  }
  if (f.options) {
    // a numeric field's choice goes back as a number (mount's field handler reads `type`)
    return el("select", "", Object.entries(f.options).map(([val, k]) => el("option", "", [t(S(k))], { value: val })), {
      value: v[f.name],
      field: f.name,
      ...(f.numeric ? { type: "number" } : {}),
    });
  }
  if (f.kind === "number") return el("input", "num", [], { type: "number", value: v[f.name], step: 1, min: f.min, max: f.max, field: f.name });
  if (f.kind === "bool") return el("input", "check", [], { type: "checkbox", checked: !!v[f.name], field: f.name });
  if (f.kind === "text") return el("input", "text", [], { type: "text", value: v[f.name] || "", field: f.name });
  if (f.kind === "hotkey") {
    const kids = [t(v[f.name] || S("set.off")), button("btn.capture", "capture", { field: f.name })];
    const w = ((s && s.warnings) || {})[f.name];
    if (w) kids.push(el("span", "warning", [t(w)]));
    return el("span", "chord", kids);
  }
  if (f.kind === "file") {
    if (web) return el("span", "", []);
    return el("span", "file", [
      el("input", "file", [], { type: "file", accept: "image/png,image/jpeg,image/webp", upload: "background" }),
      button("btn.remove_background", "remove_background"),
    ]);
  }
  return el("span", "", []);
}

/**
 * Item compare phase 3a: the main-skill picker under the build line (the app only; the localhost
 * page shows the build line with the main skill and its mark, and no picker). Option labels come
 * rendered from Rust; the chosen index goes back as `set_main_group`.
 */
export function mainPicker(b, opts = {}) {
  if (opts.web || !b || !b.picker) return [];
  const p = b.picker;
  const select = el(
    "select",
    "main-pick",
    (p.options || []).map((o) => el("option", "", [t(o.label)], { value: o.index })),
    { value: p.choice, choose: { action: "set_main_group", key: "index" } },
  );
  return [
    el("div", "field-line main-picker", [el("label", "field-label", [t(p.label)]), select]),
    el("p", "help", [t(S("help.build_main"))], { help: "build_main" }),
  ];
}

/** The settings form (RB): every field with its help line beneath, restart notes. */
export function renderSettings(s, edited, status, opts = {}) {
  const v = edited || (s && s.values) || {};
  const restartFields = (s && s.restart_fields) || [];
  // the spirit's settings only where the spirit presents (window mode and macOS say false)
  const spiritRows = !(s && s.spirit_capable === false);
  const rows = SETTINGS_FIELDS.filter((f) => spiritRows || !f.name.startsWith("spirit_")).map((f) => {
    const kids = [el("label", "field-label", [t(S(f.label))]), control(f, s, v, opts.web)];
    if (restartFields.includes(f.name)) kids.push(el("span", "restart", [t(S("set.restart"))]));
    const help = opts.web && f.webHelp ? f.webHelp : f.help;
    const helps = [el("p", "help", [t(S(help))], { help: f.name })];
    if (f.extraHelp) helps.push(el("p", "help privacy", [t(S(f.extraHelp))]));
    return el("div", "field", [el("div", "field-line", kids), ...helps]);
  });
  // B1-4, B5-4: the first start names the hotkeys and the league step
  const welcome =
    s && s.first_launch
      ? [
          el("p", "welcome", [
            t(
              S("set.welcome")
                .replace("{hotkey}", v.hotkey || "")
                .replace("{locked}", v.locked_hotkey || "")
                .replace("{focus}", v.focus_hotkey || S("set.off")),
            ),
          ]),
        ]
      : [];
  const pending = (s && s.restart_pending) || [];
  const pendingLabels = pending.map((p) => {
    const f = SETTINGS_FIELDS.find((x) => x.name === p);
    return f ? S(f.label) : p;
  });
  // UL3, LG1: the Data line, and why the league list could not be fetched
  const status1 = [el("p", "data-line", [t((s && s.data_line) || "")])];
  if (s && s.leagues_error) status1.push(el("p", "error", [t(s.leagues_error)]));
  // 0.4.1 L2/R14: the saved league is missing from a fresh list (never changed by itself)
  if (s && s.league_saved_missing) status1.push(el("p", "error league-missing", [t(s.league_saved_missing)]));
  // round (s) UP3: a newer release (the app only; the localhost page has no menu commands)
  if (!opts.web) status1.push(...updateStrip(s && s.update));
  // PD1: version, data pack and PoB commit; the project's pages
  const about = [el("p", "about", [t((s && s.about) || "")])];
  if (s && s.update_status) about.push(el("p", "update-status", [t(s.update_status)]));
  if (!opts.web) {
    about.push(
      el("div", "buttons small", [
        button("btn.check_updates", "check_updates"),
        button("btn.open_releases", "open_releases"),
        button("btn.open_issues", "open_issues"),
      ]),
    );
  }
  // item compare: the saved build's line (facts only) and, in the app, "Remove build"
  const buildRow = [el("label", "field-label", [t(S("set.build"))]), el("span", "build-line", [t((s && s.build && s.build.line) || S("build.none"))])];
  if (!opts.web && s && s.build) buildRow.push(button("btn.remove_build", "remove_build"));
  return el("div", "settings", [
    el("h1", "header", [t(S("set.title"))]),
    ...status1,
    el("div", "field build", [el("div", "field-line", buildRow), ...mainPicker(s && s.build, opts)]),
    ...welcome,
    el("p", "path", [t((s && s.path) || "")]),
    ...rows,
    el("div", "buttons", [
      button("btn.save", "save"),
      button("btn.refresh_leagues", "refresh_leagues"),
      button("btn.localhost_start", "localhost_start"),
      button("btn.localhost_stop", "localhost_stop"),
    ]),
    el("p", "status", [t(status || "")]),
    ...list("sec.restart_pending", pendingLabels),
    ...list("sec.notes", (s && s.notes) || []),
    el("div", "footer", about),
  ]);
}
