// The paste window.
import { setStrings, applyLabels, S } from "./strings.js";
import { pasteParse, getStrings, onView } from "./bridge.js";

const text = document.getElementById("text");
const status = document.getElementById("status");

async function loadStrings() {
  const s = await getStrings();
  setStrings(s.language, s.strings);
  applyLabels(document);
}

document.getElementById("parse").addEventListener("click", () => {
  // item compare: a build code loads in PoB first (edit 1); item text opens the panel
  status.textContent = S("paste.loading");
  pasteParse(text.value).then(
    (r) => (status.textContent = r && r.build ? String(r.build.line || "") : ""),
    (e) => (status.textContent = String(e)),
  );
});
loadStrings();
onView(() => loadStrings());
