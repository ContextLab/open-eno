// The task of the moment: its label and its own clock, one button for each saved label, and
// a field for a new one. A label is always set as text.
import { button, el, freshId } from "../dom.js";
import { clock } from "../format.js";
import { say, WORDS } from "../wording.js";
import { createPager } from "./pager.js";

/** How many saved labels are offered at a time; the rest are a press of "Next" away. */
export const LABELS_SHOWN = 2;

const W = WORDS.session;

/**
 * Put the task switch into `container`. `labels`: the saved labels. `onSwitch(label)` is
 * called with the label to switch to (null for no task) and may return a promise;
 * `onNewLabel(label)` when a label was typed that is not among the saved ones.
 */
export function createTaskSwitch(container, { labels = [], onSwitch, onNewLabel } = {}) {
  let saved = [...labels];
  let current = null;
  // What a person typed is marked `data-typed`: it alone may be cut with an ellipsis.
  const name = el("p", { class: "task-current", role: "task-current", "data-typed": "" });
  const time = el("span", { class: "task-clock figure", role: "task-clock" });
  const quick = el("div", { class: "task-quick", role: "task-quick" });
  const id = freshId("task-new");
  const field = el("input", { class: "input", id, type: "text", maxlength: "60", role: "task-new", autocomplete: "off" });
  field.setAttribute("aria-describedby", `${id}-hint`);
  const add = button(W.task_add, { role: "task-add" });
  const go = async (label) => {
    try {
      await onSwitch?.(label);
    } catch {
      // The app says why in its alert line.
    }
  };
  const submit = () => {
    const label = field.value.trim();
    if (!label) return;
    if (!saved.includes(label)) {
      saved = [...saved, label];
      onNewLabel?.(label);
      showQuick();
      // The new label is the last: its page is shown, so that it is seen at once.
      pager.go(pager.pages() - 1);
    }
    field.value = "";
    go(label);
  };
  add.addEventListener("click", submit);
  field.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      submit();
    }
  });

  const none = button(W.task_none, { role: "task-none", onclick: () => go(null) });
  none.classList.add("btn-small");
  const pager = createPager({
    role: "task-labels",
    perPage: LABELS_SHOWN,
    render: (labels) => {
      // The buttons are made anew; the keyboard's focus stays on the label it was on.
      const focused = quick.contains(document.activeElement) ? document.activeElement.dataset.label : null;
      quick.replaceChildren(
        ...labels.map((label) => {
          const b = button("", { role: "task-label", onclick: () => go(label) });
          b.classList.add("btn-small");
          b.textContent = label;
          b.title = label;
          b.dataset.label = label;
          b.dataset.typed = "";
          b.setAttribute("aria-pressed", String(label === current));
          return b;
        }),
      );
      quick.hidden = labels.length === 0;
      if (focused !== null) [...quick.children].find((b) => b.dataset.label === focused)?.focus();
    },
  });
  function showQuick() {
    pager.set(saved, true);
    none.setAttribute("aria-pressed", String(current === null));
  }

  const root = el("section", { class: "task-switch", role: "task-switch" }, [
    el("h2", { class: "visually-hidden", text: W.task }),
    name,
    el("div", { class: "task-now" }, [time, none]),
    quick,
    pager.element,
    el("div", { class: "task-new" }, [
      el("label", { class: "visually-hidden", for: id, text: W.task_new }),
      field,
      add,
    ]),
    el("p", { class: "visually-hidden", id: `${id}-hint`, text: W.task_new_hint }),
  ]);
  field.placeholder = W.task_new;
  container.append(root);
  showQuick();

  return {
    root,
    /** The task now (null for none) and how long it has run, in seconds. */
    set(label, seconds) {
      const changed = label !== current;
      current = label ?? null;
      // Text, never markup.
      name.textContent = current ?? W.task_none;
      name.title = name.textContent;
      time.textContent = say(W.task_for, { clock: clock(seconds) });
      if (changed) showQuick();
    },
    setLabels(next) {
      saved = [...next];
      showQuick();
    },
    dispose() {
      root.remove();
    },
  };
}
