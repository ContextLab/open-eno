// Making elements. Text is always set as text, never as markup.

/**
 * An element. `props`: `text`, `class`, `role` (the `data-role` the tests find it by), any
 * `data-…`, `aria-…` or other attribute named in ATTRIBUTES is set as an attribute; the rest
 * are set as properties. Children are nodes or strings; null and false are left out.
 */
const ATTRIBUTES = new Set(["for", "tabindex", "list", "colspan", "scope", "maxlength", "name", "aria", "role"]);

export function el(tag, props = {}, children = []) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (value === undefined || value === null) continue;
    if (name === "text") node.textContent = value;
    else if (name === "class") node.className = value;
    else if (name === "role") node.setAttribute("data-role", value);
    else if (name === "aria_role") node.setAttribute("role", value);
    else if (name.startsWith("data-") || name.startsWith("aria-") || ATTRIBUTES.has(name)) node.setAttribute(name, value);
    else if (name.startsWith("on") && typeof value === "function") node.addEventListener(name.slice(2), value);
    else node[name] = value;
  }
  for (const child of [].concat(children)) {
    if (child === null || child === undefined || child === false) continue;
    node.append(child);
  }
  return node;
}

/** A button. `kind` is `primary`, `quiet` (the default) or `danger`. */
export function button(text, { role, kind = "quiet", onclick, ...rest } = {}) {
  return el("button", { type: "button", class: `btn btn-${kind}`, text, role, onclick, ...rest });
}

let ids = 0;
/** An id no other element has. */
export const freshId = (prefix) => `${prefix}-${(ids += 1)}`;

/** An on-off choice drawn as a switch, with its label. Returns the row and the input. */
export function switchRow(label, { role, checked = false, onchange, note } = {}) {
  const id = freshId("switch");
  const input = el("input", { type: "checkbox", class: "switch", id, role, checked });
  input.setAttribute("role", "switch");
  input.addEventListener("change", () => onchange?.(input.checked));
  const noteNode = el("p", { class: "field-note", id: `${id}-note` });
  input.setAttribute("aria-describedby", `${id}-note`);
  const row = el("div", { class: "switch-row" }, [
    el("div", { class: "switch-words" }, [el("label", { for: id, text: label }), noteNode]),
    input,
  ]);
  const set = ({ checked: on, disabled, note: words }) => {
    if (on !== undefined) input.checked = on;
    if (disabled !== undefined) {
      input.disabled = disabled;
      input.setAttribute("aria-disabled", String(disabled));
      row.classList.toggle("is-off", disabled);
    }
    if (words !== undefined) noteNode.textContent = words ?? "";
  };
  set({ note: note ?? "" });
  return { row, input, set };
}

/**
 * A group of radio buttons drawn as segments (or as cards with `cards`). `options` is a list
 * of `{ value, label, note }`. The arrow keys move the choice, as they do for radio buttons.
 */
export function radioGroup(legend, options, { role, value, onchange, cards = false } = {}) {
  const name = freshId("radio");
  const inputs = [];
  const items = options.map((option) => {
    const id = freshId("radio-option");
    const input = el("input", { type: "radio", name, id, value: String(option.value) });
    input.dataset.value = String(option.value);
    if (role) input.setAttribute("data-role", `${role}-${option.value}`);
    input.checked = String(option.value) === String(value);
    input.addEventListener("change", () => {
      if (input.checked) onchange?.(option.value);
    });
    inputs.push(input);
    return el("div", { class: cards ? "choice-card" : "seg-item" }, [
      input,
      el("label", { for: id }, [
        el("span", { class: "choice-name", text: option.label }),
        option.note ? el("span", { class: "choice-note", text: option.note }) : null,
      ]),
    ]);
  });
  const group = el("fieldset", { class: cards ? "choice-cards" : "seg", role }, [
    el("legend", { text: legend }),
    el("div", { class: cards ? "choice-cards-row" : "seg-row" }, items),
  ]);
  return {
    group,
    inputs,
    value: () => inputs.find((input) => input.checked)?.dataset.value ?? null,
    set(next) {
      for (const input of inputs) input.checked = input.dataset.value === String(next);
    },
  };
}

/** A group set apart by a rule and a heading, as the sound panel's groups are. */
export function group(heading, children = [], { role, level = "h2", note } = {}) {
  return el("section", { class: "group", role }, [
    el(level, { class: "group-heading", text: heading }),
    note ? el("p", { class: "group-note", text: note }) : null,
    ...[].concat(children),
  ]);
}
