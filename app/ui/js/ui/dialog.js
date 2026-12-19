// A dialog over the screen: the system's own modal dialog element, which keeps the focus
// inside it and closes on Escape.
import { button, el } from "../dom.js";
import { WORDS } from "../wording.js";

/**
 * Open a dialog named `name` with `title`. Returns `{ body, element, close() }`; `onClose`
 * runs once when it closes, however it was closed. `closeText` names its closing button.
 */
export function openDialog({ name, title, wide = false, closeText = WORDS.nav.close, onClose }) {
  const heading = el("h2", { class: "dialog-heading", tabindex: "-1", text: title, role: "dialog-heading" });
  const body = el("div", { class: "dialog-body" });
  const closeButton = button(closeText, { role: "dialog-close" });
  const element = el("dialog", { class: `dialog${wide ? " dialog-wide" : ""}`, role: `dialog-${name}` }, [
    el("div", { class: "dialog-head" }, [heading, closeButton]),
    body,
  ]);
  element.setAttribute("aria-labelledby", (heading.id = `dialog-${name}-heading`));
  document.body.append(element);
  let closed = false;
  const close = () => {
    if (closed) return;
    closed = true;
    if (element.open) element.close();
    element.remove();
    onClose?.();
  };
  closeButton.addEventListener("click", close);
  // Escape asks the dialog to cancel; closing it by any way ends here.
  element.addEventListener("close", close);
  element.showModal();
  heading.focus({ preventScroll: true });
  return { body, element, close };
}
