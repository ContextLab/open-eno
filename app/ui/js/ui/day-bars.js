// The seven days of a week as stacked bars: the seconds under each label on each day. The
// same numbers stand in a table beside it, so the bars are hidden from a screen reader.
import { el } from "../dom.js";
import { WORDS } from "../wording.js";

/** The labels from the bottom of a bar up. */
export const BAR_ORDER = ["focused", "calm", "neither", "no_reading", "baseline"];

export function createDayBars(container) {
  const root = el("div", { class: "day-bars", role: "day-bars", "aria-hidden": "true" });
  container.append(root);
  let drawn = null;
  return {
    root,
    /** `days`: seven objects of seconds by label; `names`: the seven day names. */
    set(days, names) {
      const totals = days.map((day) => BAR_ORDER.reduce((sum, name) => sum + (day[name] ?? 0), 0));
      const most = Math.max(1, ...totals);
      drawn = { totals, most, heights: totals.map((total) => total / most) };
      root.replaceChildren(
        ...days.map((day, i) => {
          const stack = el(
            "div",
            { class: "day-stack" },
            BAR_ORDER.map((name) => {
              if (!(day[name] > 0)) return null;
              const part = el("span", { class: `day-part total-${name}` });
              part.style.flexGrow = String(day[name]);
              return part;
            }),
          );
          stack.style.height = `${(100 * totals[i]) / most}%`;
          return el("div", { class: "day-column" }, [el("div", { class: "day-room" }, [stack]), el("span", { class: "day-name", text: names[i] })]);
        }),
      );
    },
    describe: () => drawn,
    dispose() {
      root.remove();
    },
  };
}

/** The legend of the bars: a mark and the word of each label that the week holds. */
export function barLegend(days) {
  return el(
    "ul",
    { class: "day-legend", "aria-hidden": "true" },
    BAR_ORDER.filter((name) => days.some((day) => day[name] > 0)).map((name) => el("li", { class: `total-${name}` }, [el("span", { class: "day-mark" }), el("span", { text: WORDS.states[name] })])),
  );
}
