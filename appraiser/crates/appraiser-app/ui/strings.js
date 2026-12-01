// The active interface table (F1), set from Rust's get_strings; pages look labels up here.
let table = {};
let current = "en";

export function setStrings(lang, t) {
  current = lang || "en";
  table = t || {};
}

export function language() {
  return current;
}

/** A label by key (the key itself when the table lacks it, which tests treat as an error). */
export function S(key) {
  return table[key] === undefined ? key : table[key];
}

/** Fills elements marked with data-i18n (text) and data-i18n-placeholder in a page. */
export function applyLabels(doc) {
  for (const e of doc.querySelectorAll("[data-i18n]")) e.textContent = S(e.getAttribute("data-i18n"));
  for (const e of doc.querySelectorAll("[data-i18n-placeholder]")) e.setAttribute("placeholder", S(e.getAttribute("data-i18n-placeholder")));
  doc.documentElement.setAttribute("lang", current);
}
