// The brain view with its controls and its list: the 3D view, three band buttons, a "Show
// links" switch, the caption, and beside the view the five areas with their shares and the
// six links with their values. The list holds everything the view shows, so the panel reads
// the same without 3D.
import { el, radioGroup, switchRow } from "../dom.js";
import { percent } from "../format.js";
import { AREA_ORDER, areaShares } from "../model/areas.js";
import { heldLinks } from "../model/links-hold.js";
import { createAreasView } from "../scene3d/areas-view.js";
import { LINK_PAIRS } from "../scene3d/links.js";
import { loadJson, loadMeshes } from "../scene3d/meshes.js";
import { rampColour, rampCss, shareOnRamp } from "../scene3d/ramp.js";
import { areaName, say, SIDES_CONFIRMED, WORDS } from "../wording.js";

const W = WORDS.brain;
const BANDS = ["theta", "alpha", "beta"];

/** A link's value as it is written: two decimals. */
/** A link's value to two places; one that rounds to nothing is "0.00", never "-0.00". */
export const linkValue = (value) => (Number.isFinite(value) ? (Math.abs(value) < 0.005 ? 0 : value).toFixed(2) : "");

/**
 * Put the panel into `container`. `app` (optional) gives the still setting, the stored band
 * and switch, and where changes to them are kept. `live` says the panel follows a running
 * session, whose values ease from second to second.
 */
export function createBrainPanel(container, { live = false, app = null, still = null } = {}) {
  let band = app?.state.ui.band ?? "alpha";
  let linksOn = app?.state.ui.show_links ?? true;
  let lines = [];
  let second = 0;
  let view = null;
  let disposed = false;
  let selected = null;
  const isStill = () => (still !== null ? still : Boolean(app?.state.still));

  const viewBox = el("div", { class: "brain-view", role: "brain-view" });
  const bandChoice = radioGroup(
    W.band,
    BANDS.map((b) => ({ value: b, label: W.bands[b], note: W.band_ranges[b] })),
    {
      role: "band",
      value: band,
      onchange: (next) => {
        band = next;
        app?.saveUi({ band });
        show(true);
      },
    },
  );
  const linksSwitch = switchRow(W.show_links, {
    role: "show-links",
    checked: linksOn,
    onchange: (on) => {
      linksOn = on;
      app?.saveUi({ show_links: on });
      view?.setLinksShown(on);
      show(true);
    },
  });
  const legend = el("div", { class: "brain-ramp", "aria-hidden": "true" }, [
    el("span", { text: W.ramp[0] }),
    el("span", { class: "brain-ramp-bar", style: `background: ${rampCss()}` }),
    el("span", { text: W.ramp[1] }),
  ]);

  const areaRows = AREA_ORDER.map((id) => {
    const value = el("span", { class: "brain-value figure", role: `area-share-${id}` });
    const fill = el("span", { class: "brain-meter-fill" });
    const row = el("li", { class: "brain-row", role: `area-row-${id}` }, [
      el("span", { class: "brain-name", role: `area-name-${id}`, text: areaName(id) }),
      el("span", { class: "brain-meter", "aria-hidden": "true" }, [fill]),
      value,
    ]);
    return { id, row, value, fill };
  });
  const areasState = el("p", { class: "field-note", role: "areas-state" });
  const linkRows = LINK_PAIRS.map(([a, b], i) => {
    const value = el("span", { class: "brain-value figure", role: `link-value-${i}` });
    const state = el("span", { class: "brain-link-state", role: `link-state-${i}` });
    const row = el("li", { class: "brain-row brain-link", role: `link-row-${i}` }, [
      el("span", { class: "brain-name", role: `link-name-${i}`, text: say(W.link_name, { a: WORDS.sensors[a], b: WORDS.sensors[b] }) }),
      state,
      value,
    ]);
    return { row, value, state };
  });
  const linksList = el("ul", { class: "brain-list", role: "links-list" }, linkRows.map((r) => r.row));
  const linksWait = el("p", { class: "field-note", role: "links-wait", text: W.links_wait });
  const captions = el("div", { class: "brain-captions", role: "brain-captions" }, [
    el("p", { text: W.caption }),
    el("p", { text: W.middle }),
    SIDES_CONFIRMED ? null : el("p", { text: W.sides }),
  ]);

  const root = el("div", { class: "brain-panel", role: "brain-panel" }, [
    el("div", { class: "brain-main" }, [viewBox, el("div", { class: "brain-controls" }, [bandChoice.group, linksSwitch.row]), captions]),
    el("div", { class: "brain-side" }, [
      el("section", { class: "brain-group" }, [
        el("h3", { class: "brain-heading", text: W.areas }),
        el("p", { class: "field-note", text: W.areas_note }),
        el("ul", { class: "brain-list", role: "areas-list" }, areaRows.map((r) => r.row)),
        legend,
        areasState,
      ]),
      el("section", { class: "brain-group" }, [el("h3", { class: "brain-heading", text: W.links }), linksWait, linksList]),
    ]),
  ]);
  container.append(root);

  /** What the panel shows now, as plain values (the checks read this beside the page's text). */
  function values() {
    const line = lines.find((l) => l.second === second) ?? null;
    const shares = line ? areaShares(line.areas, band) : null;
    const links = heldLinks(lines, second, band);
    return { line, shares, links };
  }

  function show(atOnce = false) {
    const { shares, links } = values();
    areaRows.forEach((r, i) => {
      const share = shares ? shares[i] : null;
      r.value.textContent = share === null ? "" : percent(share);
      r.fill.style.width = share === null ? "0" : `${Math.round(shareOnRamp(share) * 100)}%`;
      r.fill.style.background = share === null ? "transparent" : `rgb(${rampColour(shareOnRamp(share)).join(", ")})`;
      r.row.classList.toggle("is-selected", selected === r.id);
    });
    areasState.textContent = shares ? "" : second > 0 ? WORDS.states.no_reading : "";
    const waiting = links.values === null;
    linksWait.hidden = !waiting;
    linksList.hidden = waiting;
    linkRows.forEach((r, i) => {
      const on = links.shown[i];
      r.value.textContent = waiting ? "" : linkValue(links.values[i]);
      r.state.textContent = on ? W.link_shown : W.link_not_shown;
      r.row.dataset.shown = String(on);
    });
    view?.setValues({ shares, links: waiting ? null : links }, atOnce || !live);
  }

  const stop = app?.subscribe((topic) => {
    if (topic === "still") view?.setStill(isStill());
  });

  Promise.all([loadMeshes(), loadJson("areas-display.json")])
    .then(([meshes, areas]) => {
      if (disposed) return;
      view = createAreasView(viewBox, meshes, areas, { still: isStill() });
      view.setLinksShown(linksOn);
      view.onSelect((id) => {
        selected = id;
        show(true);
      });
      show(true);
    })
    .catch((error) => {
      viewBox.append(el("p", { class: "scene-message", text: String(error?.message ?? error) }));
    });

  return {
    root,
    /** Change the band shown (`theta`, `alpha` or `beta`). */
    setBand(next) {
      band = next;
      bandChoice.set(next);
      show(true);
    },
    /** The lines so far and the second to show. */
    setLines(nextLines, t) {
      lines = nextLines;
      second = t;
      show(false);
    },
    values,
    band: () => band,
    view: () => view,
    dispose() {
      disposed = true;
      stop?.();
      view?.dispose();
      root.remove();
    },
  };
}
