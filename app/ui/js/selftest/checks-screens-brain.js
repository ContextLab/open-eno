// The brain view on the demo: the list against the per-second lines, the hold rule, and (with
// WebGL) the links measured from the pixels of three views against the brain's outline.
import { percent } from "../format.js";
import { AREA_ORDER, areaShares } from "../model/areas.js";
import { heldLinks } from "../model/links-hold.js";
import { LINK_ENDS, LINK_PAIRS, linkEnds } from "../scene3d/links.js";
import { loadJson } from "../scene3d/meshes.js";
import { rampColour, shareOnRamp } from "../scene3d/ramp.js";
import { createBrainPanel, linkValue } from "../ui/brain-panel.js";
import { WORDS } from "../wording.js";
import { contrastAudit } from "./audit.js";
import { all, app, el, has, openLink, size, snap, text, until, untilSecond } from "./drive.js";
import { register, sleep } from "./run.js";

const W = WORDS.brain;
const GROUND = [0x12, 0x18, 0x26];
const VIEWS = { front: [0, 1, 0], side: [-1, 0, 0.001], top: [0, 0.08, 1] };

const isGround = (data, i) => [0, 1, 2].every((c) => Math.abs(data[i + c] - GROUND[c]) <= 4);
const isLit = (data, i) => [0, 1, 2].some((c) => data[i + c] - GROUND[c] > 40);

/** The links alone, and how many of their pixels fall outside the brain drawn alone. */
function linksAgainstOutline(view) {
  view.show("links");
  view.stage.renderNow();
  const links = view.stage.pixels();
  view.show("brain");
  view.stage.renderNow();
  const brain = view.stage.pixels();
  view.show("all");
  let lit = 0;
  let outside = 0;
  for (let i = 0; i < links.data.length; i += 4) {
    if (!isLit(links.data, i)) continue;
    lit += 1;
    if (isGround(brain.data, i)) outside += 1;
  }
  return { lit_pixels: lit, outside_brain_outline: outside, size: [links.width, links.height] };
}

function fromViews(view) {
  const out = {};
  for (const [name, direction] of Object.entries(VIEWS)) {
    view.stage.lookFrom(direction);
    out[name] = linksAgainstOutline(view);
  }
  view.stage.reset();
  view.stage.renderNow();
  return out;
}

async function pictures(name, region) {
  const made = [];
  for (const [width, height] of [
    [1024, 700],
    [1440, 900],
  ]) {
    await size(width, height);
    await sleep(250);
    const shot = await snap(`${name}_${width}`, region);
    made.push([`${name}_${width}`, shot.width, shot.height]);
  }
  await size(1280, 800);
  return made;
}

register(
  "brain_view",
  async () => {
    const a = app();
    await a.ready;
    const info = { pictures: [] };
    const areas = await loadJson("areas-display.json");
    info.display_ids = areas.areas.map((x) => x.id);
    info.display_sensors = areas.areas.map((x) => x.sensor);
    info.link_ends = linkEnds(areas.areas);
    info.link_ends_equal_the_constant = JSON.stringify(info.link_ends) === JSON.stringify(LINK_ENDS);
    info.link_ends_with_middle = info.link_ends.filter((pair) => pair.includes("middle") || pair.includes(undefined)).length;
    info.shade_bytes = atob(areas.shade).length;
    info.shade_shape = areas.shade_shape;

    // The hold rule on a built sequence: one pair drawn at 40 and at 50 only.
    const built = [40, 45, 50, 55, 60, 65].map((end) => {
      const drawn = [false, false, end === 40 || end === 50, false, false, false];
      const value = [0, 0, end / 100, 0, 0, 0];
      return {
        second: end,
        links: {
          window_end_s: end,
          value: { theta: value, alpha: value, beta: value },
          drawn: { theta: drawn, alpha: drawn, beta: drawn },
        },
      };
    });
    const shownSeconds = [];
    const heldValues = {};
    for (let t = 35; t <= 70; t += 1) {
      const held = heldLinks(built, t, "alpha");
      if (held.shown[2]) {
        shownSeconds.push(t);
        heldValues[t] = held.values[2];
      }
    }
    info.hold = {
      shown_seconds: shownSeconds,
      dropped_at: shownSeconds[shownSeconds.length - 1] + 1,
      value_at_45: heldValues[45],
      value_at_55: heldValues[55],
      other_pairs_never_shown: Array.from({ length: 36 }, (_, i) => heldLinks(built, 35 + i, "alpha").shown).every((s) => s.filter(Boolean).length <= 1),
      before_first_values_null: heldLinks(built, 39, "alpha").values === null,
    };

    // A Focus session on the demo, through the commands; the panel is fed its real lines.
    await a.saveUi({ kind: "focus", planned_s: null, music: false, band: "alpha", show_links: true });
    await a.saveSettings({ save_sessions: false, measure: "app" });
    await openLink("demo20");
    const started = await a.startSession();
    info.session_saved = started?.saved;
    const box = document.createElement("div");
    box.style.cssText = "position: fixed; inset: 0; z-index: 9000; overflow: auto; padding: 32px; background: var(--navy)";
    document.body.append(box);
    const panel = createBrainPanel(box, { live: false, app: a });
    try {
      await until(() => panel.view() !== null, 15000, "the brain view");
      const view = panel.view();
      info.webgl = Boolean(view.stage);
      info.band_buttons = all("band", box).length === 1 ? [...el("band", box).querySelectorAll("input")].map((i) => i.dataset.value) : [];
      info.names_shown = AREA_ORDER.map((id) => text(`area-name-${id}`, box));
      info.labels_in_view = view.stage ? AREA_ORDER.map((id) => text(`area-label-${id}`, box)) : null;
      info.links_named_by_sensors =
        LINK_PAIRS.every(([x, y], i) => text(`link-name-${i}`, box) === `${x} – ${y}`) && LINK_PAIRS.length === 6;
      info.link_names = LINK_PAIRS.map((_, i) => text(`link-name-${i}`, box));
      const captions = [...el("brain-captions", box).querySelectorAll("p")].map((p) => p.textContent);
      info.captions = captions;
      info.caption_lines_present = captions.includes(W.caption) && captions.includes(W.middle) && captions.includes(W.sides);
      const pageText = box.textContent.toLowerCase();
      info.says_left_or_right = /\b(left|right)\b/.test(pageText);

      // Second 30: before the first links.
      await untilSecond(30, 60000);
      const upTo = (n) => a.state.session.lines.filter((l) => l.second <= n);
      panel.setLines(upTo(30), 30);
      info.at_second_30 = {
        list_says_links_wait: !el("links-wait", box).hidden && text("links-wait", box) === W.links_wait && el("links-list", box).hidden,
        lines: upTo(30).length,
      };
      if (view.stage) info.at_second_30.links_only = fromViews(view);
      info.pictures.push(...(await pictures("brain_before_links", box)));

      // A line with no reading empties the areas.
      const none = a.state.session.lines.find((l) => l.areas === null);
      info.no_reading_second = none?.second ?? null;
      if (none) {
        panel.setLines(upTo(30), none.second);
        info.no_reading_line_empties_the_areas =
          AREA_ORDER.every((id) => text(`area-share-${id}`, box) === "") && text("areas-state", box) === WORDS.states.no_reading;
      }

      // Second 120.
      await untilSecond(120, 120000);
      const lines = upTo(120);
      panel.setLines(lines, 120);
      const line = lines.find((l) => l.second === 120);
      const perBand = {};
      let listEquals = true;
      for (const band of ["theta", "beta", "alpha"]) {
        el(`band-${band}`, box).click();
        await sleep(30);
        const wanted = areaShares(line.areas, band).map((s) => percent(s));
        const seen = AREA_ORDER.map((id) => text(`area-share-${id}`, box));
        const held = [];
        // The hold, by a plain loop of its own: a pair is shown when a window ending in 110 to 120 drew it.
        for (let pair = 0; pair < 6; pair += 1) {
          let on = false;
          let newest = -1;
          let value = null;
          let lastEnd = -1;
          let lastValue = null;
          for (const l of lines) {
            if (!l.links) continue;
            const end = l.links.window_end_s;
            if (end > 120) continue;
            if (end >= lastEnd) {
              lastEnd = end;
              lastValue = l.links.value[band][pair];
            }
            if (end >= 110 && l.links.drawn[band][pair]) {
              on = true;
              if (end >= newest) {
                newest = end;
                value = l.links.value[band][pair];
              }
            }
          }
          held.push({ on, value: on ? value : lastValue });
        }
        const listed = LINK_PAIRS.map((_, i) => el(`link-row-${i}`, box).dataset.shown === "true");
        const listedValues = LINK_PAIRS.map((_, i) => text(`link-value-${i}`, box));
        perBand[band] = {
          shares_wanted: wanted,
          shares_seen: seen,
          links_listed_as_shown: listed,
          links_held_by_independent_loop: held.map((h) => h.on),
          values_listed: listedValues,
          values_by_independent_loop: held.map((h) => linkValue(h.value)),
          states: LINK_PAIRS.map((_, i) => text(`link-state-${i}`, box)),
        };
        if (JSON.stringify(wanted) !== JSON.stringify(seen)) listEquals = false;
        if (JSON.stringify(listedValues) !== JSON.stringify(perBand[band].values_by_independent_loop)) listEquals = false;
      }
      info.list_equals_metrics_line = listEquals;
      info.per_band_at_120 = perBand;
      info.at_second_120 = {
        links_listed_as_shown: perBand.alpha.links_listed_as_shown,
        links_held_by_independent_loop: perBand.alpha.links_held_by_independent_loop,
        list_wait_hidden: el("links-wait", box).hidden,
      };
      info.contrast = contrastAudit(box);

      if (view.stage) {
        // The nodes' colours, read from the picture at each node's place.
        const shares = areaShares(line.areas, "alpha");
        view.stage.reset();
        view.stage.renderNow();
        const picture = view.stage.pixels();
        info.nodes = {};
        info.nodes_with_wrong_colour = [];
        let warmest = null;
        AREA_ORDER.forEach((id, i) => {
          const at = view.stage.project(view.nodePosition(id));
          const p = (Math.round(at.y) * picture.width + Math.round(at.x)) * 4;
          const seen = [picture.data[p], picture.data[p + 1], picture.data[p + 2]];
          const wanted = rampColour(shareOnRamp(shares[i]));
          info.nodes[id] = { share: shares[i], seen, wanted };
          if (seen.some((v, k) => Math.abs(v - wanted[k]) > 12)) info.nodes_with_wrong_colour.push(id);
          const warmth = seen[0] - seen[2];
          info.nodes[id].warmth = warmth;
          if (!warmest || warmth > warmest.warmth) warmest = { id, warmth };
        });
        // No node is warmer than the node of the largest share (two shares that round to one colour tie).
        const largest = AREA_ORDER[shares.indexOf(Math.max(...shares))];
        info.largest_share_node_is_warmest = info.nodes[largest].warmth === warmest.warmth;
        info.pictures.push(...(await pictures("brain_120", box)));

        // All six links, set for this render only, against the outline from three sides.
        info.fibres = view.fibreCheck();
        view.setValues({ shares, links: { shown: [true, true, true, true, true, true], values: [1, 1, 1, 1, 1, 1] } }, true);
        info.all_six_links = fromViews(view);
        // Each link alone, for the report: where a pixel outside the outline comes from.
        info.each_link_alone = {};
        for (let pair = 0; pair < 6; pair += 1) {
          const only = [0, 1, 2, 3, 4, 5].map((i) => i === pair);
          view.setValues({ shares, links: { shown: only, values: [1, 1, 1, 1, 1, 1] } }, true);
          const seen = fromViews(view);
          info.each_link_alone[LINK_PAIRS[pair].join("-")] = Object.fromEntries(
            Object.entries(seen).map(([name, v]) => [name, [v.lit_pixels, v.outside_brain_outline]]),
          );
        }
        view.setValues({ shares, links: { shown: [true, true, true, true, true, true], values: [1, 1, 1, 1, 1, 1] } }, true);
        info.pictures.push(...(await pictures("brain_all_six_links", box)));
        el("show-links", box).click();
        await sleep(30);
        view.show("links");
        view.stage.renderNow();
        const off = view.stage.pixels();
        let lit = 0;
        for (let i = 0; i < off.data.length; i += 4) if (isLit(off.data, i)) lit += 1;
        view.show("all");
        info.links_switched_off = { lit_pixels: lit, switch_checked: el("show-links", box).checked };
        el("show-links", box).click();
        // Clicking a name in the view marks its row in the list.
        el("area-label-middle", box).click();
        await sleep(30);
        info.selecting_a_label_marks_its_row = el("area-row-middle", box).classList.contains("is-selected");
      } else {
        info.no_3d_sentence_shown = has("no-3d", box) && text("no-3d", box) === WORDS.no_3d;
        info.pictures.push(...(await pictures("brain_120", box)));
      }
      return info;
    } finally {
      panel.dispose();
      box.remove();
      await a.endSession().catch(() => {});
      a.go("start");
    }
  },
  240000,
);
