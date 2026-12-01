// The paste window.
import { setStrings, applyLabels } from "./strings.js";
import { pasteParse, getStrings, onView } from "./bridge.js";

const text = document.getElementById("text");
const status = document.getElementById("status");

async function loadStrings() {
  const s = await getStrings();
  setStrings(s.language, s.strings);
  applyLabels(document);
}

document.getElementById("parse").addEventListener("click", () => {
  pasteParse(text.value).then(
    () => (status.textContent = ""),
    (e) => (status.textContent = String(e)),
  );
});
loadStrings();
onView(() => loadStrings());
