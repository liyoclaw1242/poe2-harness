// The only file that talks to Rust: the eleven commands and the `view` event (UI6, UI8).
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

export const isWeb = false;
export const getView = () => invoke("get_view");
export const act = (action) => invoke("act", { action });
export const pasteParse = (text) => invoke("paste_parse", { text });
export const getSettings = () => invoke("get_settings");
export const setSettings = (patch) => invoke("set_settings", { patch });
export const refreshLeagues = () => invoke("refresh_leagues");
export const getLog = (filter) => invoke("get_log", { filter });
export const menuAction = (action) => invoke("menu_action", { action });
export const localhost = (action) => invoke("localhost", { action: { action } });
export const getStrings = () => invoke("get_strings");
export const setBackground = (action) => invoke("set_background", { action });
export const onView = (f) => listen("view", (e) => f(e.payload));
