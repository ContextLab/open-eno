// The About dialog: the version, the credits and the privacy line.
import { version } from "../backend.js";
import { el } from "../dom.js";
import { say, WORDS } from "../wording.js";
import { openDialog } from "./dialog.js";

const W = WORDS.about;

export function createAboutDialog(app, { onClose } = {}) {
  const dialog = openDialog({ name: "about", title: W.heading, onClose });
  const line = el("p", { class: "about-line", role: "about-line" });
  dialog.body.append(
    line,
    el("section", { class: "about-credits" }, [
      el("h3", { class: "settings-label", text: W.credits_heading }),
      el(
        "ul",
        { class: "about-list", role: "credits" },
        W.credits.map((text) => el("li", { text })),
      ),
      el("p", { class: "field-note", text: W.headset_drawing }),
    ]),
    el("p", { class: "about-privacy", role: "about-privacy", text: WORDS.privacy }),
  );
  version().then(
    (v) => (line.textContent = say(W.line, { v })),
    () => (line.textContent = say(W.line, { v: "" })),
  );
  return dialog;
}
