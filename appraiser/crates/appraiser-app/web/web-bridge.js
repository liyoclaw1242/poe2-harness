// The localhost settings page's bridge (LH8, UI4x-1): served as bridge.js under the token path.
// The only file that calls fetch, and only the relative settings URL under that path.

async function call(method, body) {
  const init = { method, headers: {}, credentials: "omit", cache: "no-store" };
  if (body !== undefined) {
    init.headers["Content-Type"] = "application/json";
    init.body = JSON.stringify(body);
  }
  const r = await fetch("api/settings", init);
  const data = await r.json().catch(() => null);
  if (!r.ok) throw data && data.errors ? data : `the page answered ${r.status}`;
  return data;
}

const unavailable = () => Promise.reject("not available on the localhost page");

export const getSettings = () => call("GET");
export const setSettings = (patch) => call("POST", patch);
export const refreshLeagues = unavailable;
export const localhost = unavailable;
export const getView = unavailable;
export const act = unavailable;
export const pasteParse = unavailable;
export const getLog = unavailable;
export const menuAction = unavailable;
export const onView = () => {};
