// The frame every screen sits in: the app's name, the screen's heading (which takes the
// focus when the screen changes), the screen's own navigation, a line for what went wrong
// and a line for what just happened.
import { el } from "../dom.js";
import { WORDS } from "../wording.js";

export function createFrame(root) {
  const heading = el("h1", { class: "frame-heading", tabindex: "-1", role: "heading" });
  const nav = el("nav", { class: "frame-nav", role: "nav" });
  const alert = el("p", { class: "frame-alert", aria_role: "alert", role: "alert" });
  const status = el("p", { class: "frame-status", aria_role: "status", role: "status" });
  const body = el("main", { class: "frame-body", role: "screen" });
  const frame = el("div", { class: "frame" }, [
    el("header", { class: "frame-head" }, [
      el("div", { class: "frame-title" }, [el("span", { class: "frame-app", text: WORDS.app.name }), heading]),
      nav,
    ]),
    alert,
    status,
    body,
  ]);
  root.replaceChildren(frame);
  let statusTimer = null;
  return {
    body,
    nav,
    /** Name the screen; `focus` moves the keyboard's focus to the heading. */
    heading(text, focus = true) {
      heading.textContent = text;
      if (focus) heading.focus({ preventScroll: true });
    },
    /** Say what went wrong, as one sentence; an empty text clears the line. */
    alert(text) {
      alert.textContent = text ?? "";
      alert.classList.toggle("is-shown", Boolean(text));
    },
    alertText: () => alert.textContent,
    /** Say what just happened; it clears itself after a while. */
    status(text) {
      status.textContent = text ?? "";
      status.classList.toggle("is-shown", Boolean(text));
      clearTimeout(statusTimer);
      if (text) statusTimer = setTimeout(() => this.status(""), 6000);
    },
    /** Empty the screen's place and its navigation for the next screen. */
    clear() {
      body.replaceChildren();
      nav.replaceChildren();
      body.className = "frame-body";
    },
    dispose() {
      clearTimeout(statusTimer);
      root.replaceChildren();
    },
  };
}
