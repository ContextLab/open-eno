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
  let readAll = null;
  const whole = { alert: "", status: "" };
  /**
   * Put a sentence in its line. One that does not fit the two lines the head has room for
   * is not cut: the line then says that there is a message (a screen reader is still given
   * the whole of it) and a button opens it whole.
   */
  const put = (line, kind, text) => {
    whole[kind] = text ?? "";
    line.replaceChildren(el("span", { class: "frame-words", text: whole[kind] }));
    line.classList.toggle("is-shown", Boolean(text));
    line.classList.remove("is-long");
    if (!text || line.scrollHeight <= line.clientHeight + 1) return;
    line.classList.add("is-long");
    line.replaceChildren(
      el("span", { class: "visually-hidden", text: whole[kind] }),
      el("span", { class: "frame-words", "aria-hidden": "true", text: WORDS.message[kind] }),
      button(WORDS.message.read, { role: `${kind}-read`, onclick: () => readAll?.(whole[kind]) }),
    );
    line.lastChild.classList.add("btn-small");
  };
  const again = () => {
    if (whole.alert) put(alert, "alert", whole.alert);
    if (whole.status) put(status, "status", whole.status);
  };
  window.addEventListener("resize", again);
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
      put(alert, "alert", text);
    },
    alertText: () => whole.alert,
    /** `fn(text)` shows a message whole, for one that is too long for the head. */
    onReadAll(fn) {
      readAll = fn;
    },
    /** Say what just happened; it clears itself after a while. */
    status(text) {
      put(status, "status", text);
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
      window.removeEventListener("resize", again);
      root.replaceChildren();
    },
  };
}
