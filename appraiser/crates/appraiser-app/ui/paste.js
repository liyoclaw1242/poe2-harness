// The paste window.
import { pasteParse } from "./bridge.js";

const text = document.getElementById("text");
const status = document.getElementById("status");
document.getElementById("parse").addEventListener("click", () => {
  pasteParse(text.value).then(() => (status.textContent = ""), (e) => (status.textContent = String(e)));
});
