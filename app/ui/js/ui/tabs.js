// Tabs: a row of tabs and one panel showing at a time, in the usual pattern (the arrow keys
// move along the row and choose, only the chosen tab is in the Tab order). Every panel keeps
// its place and its size while another shows, so what is drawn in it stays drawn.
import { el, freshId } from "../dom.js";

/**
 * `tabs`: `[{ id, text, content }]`, `content` a node or a list of nodes. Returns
 * `{ element, select(id), selected(), panel(id), tab(id) }`; `onchange(id)` runs when a
 * person or `select` changes the tab.
 */
export function createTabs({ role, label, tabs, selected = tabs[0]?.id, onchange } = {}) {
  const base = freshId("tabs");
  let now = selected;
  const buttons = new Map();
  const panels = new Map();
  const list = el("div", { class: "tab-list", aria_role: "tablist", role: `${role}-tabs` });
  if (label) list.setAttribute("aria-label", label);
  const stack = el("div", { class: "tab-stack" });
  for (const tab of tabs) {
    const button = el("button", { class: "tab", type: "button", aria_role: "tab", role: `${role}-tab-${tab.id}`, text: tab.text, id: `${base}-tab-${tab.id}` });
    const panel = el("div", { class: "tab-panel", aria_role: "tabpanel", role: `${role}-panel-${tab.id}`, id: `${base}-panel-${tab.id}` }, [].concat(tab.content ?? []));
    button.setAttribute("aria-controls", panel.id);
    panel.setAttribute("aria-labelledby", button.id);
    button.addEventListener("click", () => select(tab.id, true));
    buttons.set(tab.id, button);
    panels.set(tab.id, panel);
    list.append(button);
    stack.append(panel);
  }
  const ids = tabs.map((tab) => tab.id);
  list.addEventListener("keydown", (e) => {
    const at = ids.indexOf(now);
    const to = { ArrowRight: (at + 1) % ids.length, ArrowLeft: (at + ids.length - 1) % ids.length, Home: 0, End: ids.length - 1 }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    select(ids[to], true);
    buttons.get(ids[to]).focus();
  });

  function show() {
    for (const id of ids) {
      const on = id === now;
      const button = buttons.get(id);
      button.setAttribute("aria-selected", String(on));
      button.tabIndex = on ? 0 : -1;
      button.classList.toggle("is-selected", on);
      const panel = panels.get(id);
      panel.classList.toggle("is-away", !on);
      panel.setAttribute("aria-hidden", String(!on));
      panel.inert = !on;
    }
  }
  function select(id, tell = false) {
    if (!panels.has(id) || id === now) return;
    now = id;
    show();
    // What is drawn only while it shows (a 3D view, a chart) draws now.
    panels.get(id).dispatchEvent(new CustomEvent("tab-shown", { bubbles: true }));
    if (tell) onchange?.(id);
  }
  show();
  const element = el("div", { class: "tabs", role }, [list, stack]);
  return { element, list, select, selected: () => now, panel: (id) => panels.get(id), tab: (id) => buttons.get(id) };
}
