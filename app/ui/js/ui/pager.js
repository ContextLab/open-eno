// A list that can grow is shown a page at a time, with "Previous" and "Next" and a count
// ("1–8 of 23"): nothing in the app scrolls.
import { button, el } from "../dom.js";
import { WORDS, say } from "../wording.js";

/**
 * `render(items, first)` shows one page (`first` is the index of its first item in the whole
 * list); `onPage(page)` is told the page shown. Returns `{ element, set(items, keepPage), page(), pages(), go(page) }`; `element`
 * is the row of controls, hidden while the list has one page.
 */
export function createPager({ role, perPage, render, onPage = null }) {
  let items = [];
  let page = 0;
  const count = el("span", { class: "pager-count figure", role: `${role}-count` });
  const prev = button(WORDS.pager.prev, { role: `${role}-prev`, onclick: () => go(page - 1) });
  const next = button(WORDS.pager.next, { role: `${role}-next`, onclick: () => go(page + 1) });
  prev.classList.add("btn-small");
  next.classList.add("btn-small");
  const element = el("div", { class: "pager", role: `${role}-pager` }, [prev, count, next]);
  element.dataset.pager = "true";
  const pages = () => Math.max(1, Math.ceil(items.length / perPage));
  function show() {
    const first = page * perPage;
    const shown = items.slice(first, first + perPage);
    render(shown, first);
    // A list that has shrunk to one page puts its buttons away; the keyboard's focus, if it
    // was on one of them, goes to the first thing of the list instead of nowhere.
    const heldFocus = element.contains(document.activeElement);
    element.hidden = items.length <= perPage;
    if (heldFocus && element.hidden) element.parentElement?.querySelector("button:not([disabled]), a[href], [tabindex='0']")?.focus();
    count.textContent = items.length ? say(WORDS.pager.count, { from: first + 1, to: first + shown.length, n: items.length }) : "";
    // A button that is pressed at the end of the list goes out of use: the focus moves to
    // the other one, so that a keyboard user is not left nowhere.
    const had = document.activeElement;
    prev.disabled = page === 0;
    next.disabled = page >= pages() - 1;
    if (had === prev && prev.disabled && !next.disabled) next.focus();
    if (had === next && next.disabled && !prev.disabled) prev.focus();
    element.dataset.page = String(page);
    onPage?.(page);
  }
  function go(to) {
    page = Math.max(0, Math.min(pages() - 1, to));
    show();
  }
  return {
    element,
    set(list, keepPage = false) {
      items = list;
      page = keepPage ? Math.min(page, pages() - 1) : 0;
      show();
    },
    page: () => page,
    pages,
    go,
  };
}
