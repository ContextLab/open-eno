// A message too long for its place in the head, shown whole: what went wrong, or what just
// happened, in a dialog of its own. The Log's note of a session is shown the same way.
import { el } from "../dom.js";
import { WORDS } from "../wording.js";
import { openDialog } from "./dialog.js";

export function createMessageDialog(app, { text = "", heading = WORDS.message.heading, lead = "", onClose } = {}) {
  const dialog = openDialog({ name: "message", title: heading, onClose });
  if (lead) dialog.body.append(el("p", { class: "field-note", role: "message-lead", text: lead }));
  dialog.body.append(el("p", { class: "message-words", role: "message-words", text }));
  return dialog;
}
