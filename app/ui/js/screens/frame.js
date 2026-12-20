// The frame every screen sits in: the app's name, the screen's heading (which takes the
// focus when the screen changes), the screen's own navigation, a line for what went wrong
// and a line for what just happened.
import { button, el } from "../dom.js";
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
      // What went wrong and what just happened are said in the head, beside the heading:
      // a sentence that comes and goes moves nothing below it.
      el("div", { class: "frame-says" }, [alert, status]),
      nav,
    ]),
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
      alert.title = text ?? "";
      alert.classList.toggle("is-shown", Boolean(text));
    },
    alertText: () => alert.textContent,
    /** Say what just happened; it clears itself after a while. */
    status(text) {
      status.textContent = text ?? "";
      status.title = text ?? "";
      status.classList.toggle("is-shown", Boolean(text));
      clearTimeout(statusTimer);
      if (text) statusTimer = setTimeout(() => this.status(""), 6000);
    },
    /**
     * The navigation, the same on every screen and in the same order: Back (on a screen
     * opened from another), New session, Work log, Settings, About. The screen's own entry
     * is left out. `back` is `{ role, go }`; `here` is `"start"`, `"log"` or null; `session`
     * leaves out the two that would leave a running session. `roles` renames an entry's role.
     */
    standardNav(app, { back = null, here = null, session = false, roles = {} } = {}) {
      const items = [];
      if (back) items.push(button(WORDS.nav.back, { role: back.role ?? "nav-back", onclick: back.go }));
      if (!session && here !== "start") items.push(button(WORDS.nav.new_session, { role: roles.start ?? "open-start", onclick: () => app.go("start") }));
      if (!session && here !== "log") items.push(button(WORDS.nav.log, { role: roles.log ?? "open-log", onclick: () => app.go("log") }));
      items.push(
        button(WORDS.nav.settings, { role: "open-settings", onclick: () => app.open("settings") }),
        button(WORDS.nav.about, { role: "open-about", onclick: () => app.open("about") }),
      );
      nav.replaceChildren(...items);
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
