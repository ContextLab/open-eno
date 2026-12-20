// The Network screen on the Focus session the run saved: what it shows at a scrubbed second
// is compared with the saved lines, read here from the backend apart from the screen.
import { percent } from "../format.js";
import { areaShares, AREA_ORDER } from "../model/areas.js";
import { heldLinks } from "../model/links-hold.js";
import { linkValue } from "../ui/brain-panel.js";
import { say, WORDS } from "../wording.js";
import { contrastAudit } from "./audit.js";
import { all, app, click, el, has, press, size, snap, text, until, everyPage } from "./drive.js";
import { invoke, register, sleep } from "./run.js";

const W = WORDS.network;
const MARKUP_LABEL = 'Read, "notes" <b>';
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

async function open(params) {
  const a = app();
  a.go("network", params);
  await until(() => a.screen() === "network" && a.currentScreen()?.built?.() && a.currentScreen().built().brain.view(), 20000, "the Network screen");
  return a.currentScreen().built();
}

function scrub(second) {
  const range = el("scrubber");
  range.value = String(second);
  range.dispatchEvent(new Event("input", { bubbles: true }));
}

/** The panel's words and values at the scrubbed second against the saved lines. */
function panelAgainst(lines, built, t, band) {
  const line = lines.find((l) => l.second === t) ?? null;
  const values = built.brain.values();
  const shares = line ? areaShares(line.areas, band) : null;
  const sharesShown = AREA_ORDER.map((id) => text(`area-share-${id}`));
  const held = heldLinks(lines, t, band);
  const rows = [0, 1, 2, 3, 4, 5].map((i) => ({ shown: el(`link-row-${i}`).dataset.shown === "true", value: text(`link-value-${i}`) }));
  return {
    line_is_the_saved_line: values.line === line || same(values.line, line),
    shares_equal: shares === null ? sharesShown.every((s) => s === "") : same(sharesShown, shares.map((s) => percent(s))),
    links_equal: same(values.links, held) && (held.values === null || rows.every((row, i) => row.shown === held.shown[i] && row.value === linkValue(held.values[i]))),
    shown: held.shown,
  };
}

register(
  "network",
  async () => {
    const a = app();
    await a.ready;
    const info = { pictures: [] };
    const listed = (await invoke("list_sessions")).sessions;
    const focus = listed.find((entry) => entry.kind === "focus" && entry.tasks.some((task) => task.label === MARKUP_LABEL));
    const desk = listed.find((entry) => entry.kind === "record_only");
    if (!focus || !desk) throw new Error("the run has not saved the Focus and the Record-only session");
    const detail = await invoke("read_session", { id: focus.id });
    const lines = detail.metrics;
    await a.saveUi({ band: "alpha", show_links: true });
    await size(1440, 900);
    let built = await open({ id: focus.id });

    info.bands = ["theta", "alpha", "beta"].filter((band) => has(`band-${band}`));
    info.lines = lines.length;
    info.lines_with_links_in_metrics = lines.filter((line) => line.links).length;

    // Scrubbed seconds, in each band.
    const looked = [];
    for (const band of ["alpha", "theta", "beta"]) {
      click(`band-${band}`);
      await sleep(60);
      for (const t of [5, 39, 40, 61, 100, 130, 181, 262, 300]) {
        scrub(t);
        looked.push({ band, t, second_shown: built.second(), ...panelAgainst(lines, built, t, band) });
      }
    }
    info.looked = looked.length;
    info.seconds_that_differ = looked.filter((x) => !(x.line_is_the_saved_line && x.shares_equal && x.second_shown === x.t)).map((x) => [x.band, x.t]);
    info.links_that_differ = looked.filter((x) => !x.links_equal).map((x) => [x.band, x.t]);
    info.panel_line_equals_metrics_at_scrubbed_second = info.seconds_that_differ.length === 0;
    info.panel_links_equal_held_links = info.links_that_differ.length === 0;
    click("band-alpha");
    await sleep(60);

    // The keyboard: an arrow key moves one second.
    scrub(130);
    el("scrubber").focus();
    await press("right");
    await until(() => built.second() === 131, 3000, "the scrubber at 131").catch(() => {});
    const afterRight = built.second();
    await press("left");
    await press("left");
    await until(() => built.second() === 129, 3000, "the scrubber at 129").catch(() => {});
    info.arrow_keys = { after_right: afterRight, after_two_left: built.second() };
    info.arrow_key_moved_scrubber_by_one_second = afterRight === 131 && built.second() === 129;

    // The words beside the scrubber.
    const positions = [];
    for (const t of [59, 60, 130, 200, 299]) {
      scrub(t);
      const stretch = [...focus.tasks].reverse().find((s) => s.start_s <= t - 1) ?? focus.tasks[0];
      const wanted = say(W.position_words, { minute: Math.floor(t / 60), second: t % 60, task: stretch.label ?? WORDS.session.task_none });
      positions.push({ t, words: text("position-words"), wanted, valuetext: el("scrubber").getAttribute("aria-valuetext") });
    }
    info.positions = positions.map((p) => p.words);
    info.position_words_name_minute_and_task = positions.every((p) => p.words === p.wanted && p.valuetext === p.wanted) && new Set(positions.map((p) => p.words.split(", ")[2])).size === 3;

    // The strip: every window as computed, nothing before the first window, nothing where
    // the engine did not draw the pair.
    const d = built.strip.describe();
    info.strip_windows = d.windows;
    info.first_window_end_s = d.first_window_end_s;
    const canvas = built.strip.canvas;
    const c = canvas.getContext("2d");
    const ratio = canvas.width / canvas.clientWidth;
    const alphaAt = (window_end_s, pair) => {
      const at = built.strip.cellAt(window_end_s, pair);
      return c.getImageData(Math.round(at.x * ratio), Math.round(at.y * ratio), 1, 1).data[3];
    };
    let drawnCells = 0;
    let emptyCells = 0;
    const wrong = [];
    for (const line of lines) {
      if (!line.links) continue;
      line.links.drawn.alpha.forEach((on, pair) => {
        const alpha = alphaAt(line.links.window_end_s, pair);
        if (on) drawnCells += 1;
        else emptyCells += 1;
        if (on !== alpha > 0) wrong.push([line.links.window_end_s, pair, on, alpha]);
        if (on !== d.cells[pair].includes(line.links.window_end_s)) wrong.push([line.links.window_end_s, pair, "described"]);
      });
    }
    info.strip_cells = { drawn: drawnCells, empty: emptyCells, wrong: wrong.slice(0, 6) };
    info.strip_empty_where_not_drawn = wrong.length === 0 && drawnCells > 0 && emptyCells > 0;
    // Before the first window: every row empty at seconds 5 to 30 (a cell reaches back 5 s).
    const before = [];
    for (let end = 10; end <= 35; end += 5) for (let pair = 0; pair < 6; pair += 1) before.push(alphaAt(end, pair));
    info.strip_empty_before_second_40 = d.first_window_end_s >= 40 && before.every((alpha) => alpha === 0);

    // One pair's mean in each task, recomputed here by a plain loop.
    const byTask = [];
    for (const pair of [0, 4]) {
      const select = el("pair-select");
      select.value = String(pair);
      select.dispatchEvent(new Event("change", { bubbles: true }));
      const rows = everyPage("by-task", () => all("by-task-table")[0].querySelectorAll("tbody tr"));
      focus.tasks.forEach((stretch, i) => {
        let sum = 0;
        let n = 0;
        for (const line of lines) {
          if (!line.links) continue;
          const end = line.links.window_end_s;
          const next = focus.tasks[i + 1];
          if (end >= stretch.start_s && (!next || end < next.start_s)) {
            sum += line.links.value.alpha[pair];
            n += 1;
          }
        }
        const row = rows[i];
        byTask.push({
          pair,
          task: stretch.label,
          wanted: n ? sum / n : null,
          windows: n,
          shown_mean: row ? row.dataset.mean : null,
          shown_windows: row ? Number(row.dataset.windows) : null,
          words: row ? row.querySelector('[data-role="by-task-mean"]').textContent : null,
        });
      });
      info.by_task_rows = rows.length;
    }
    info.by_task = byTask;
    info.by_task_means_equal_independent_sum =
      info.by_task_rows === focus.tasks.length &&
      byTask.every((r) => r.shown_windows === r.windows && (r.wanted === null ? r.shown_mean === "" : Math.abs(Number(r.shown_mean) - r.wanted) < 1e-12 && r.words === linkValue(r.wanted))) &&
      byTask.some((r) => r.windows > 0);
    info.windows_in_rows_add_up = byTask.filter((r) => r.pair === 0).reduce((sum, r) => sum + r.windows, 0) === info.lines_with_links_in_metrics;

    // The strongest links shown at second 130: the held ones, strongest first.
    scrub(130);
    const held = heldLinks(lines, 130, "alpha");
    const wantedOrder = [0, 1, 2, 3, 4, 5].filter((i) => held.shown[i]).sort((x, y) => held.values[y] - held.values[x]);
    info.strongest = all("strongest-row").map((row) => Number(row.dataset.pair));
    info.strongest_equal_held = same(info.strongest, wantedOrder) && wantedOrder.length > 0;

    // The session's average beside it.
    el("network-view-tab-average").click();
    await sleep(60);
    info.average_shown = el("average").getClientRects().length > 0 && getComputedStyle(el("average")).visibility === "visible" && text("average-link-0") !== "";
    info.contrast = contrastAudit();
    info.pictures.push((await snap("network_1440"), "network_1440"));
    el("network-view-tab-brain").click();

    // Play: from second 250 to the end.
    // A system that asks for less motion (a CI runner does) would step instead: the session
    // is played with motion allowed, whatever the system asks.
    info.system_asks_for_less_motion = matchMedia("(prefers-reduced-motion: reduce)").matches;
    a.setStill(false);
    await sleep(50);
    scrub(250);
    const t0 = performance.now();
    click("network-play");
    info.play_words_while_playing = text("network-play");
    await until(() => built.second() === lines.length && el("network-play").dataset.playing === "false", 20000, "the end of the session while playing");
    info.play_took_ms = Math.round(performance.now() - t0);
    info.play_reached_the_end = built.second() === lines[lines.length - 1].second && text("network-play") === W.play;
    a.setStill(null);

    // Reduced motion: one second a press.
    scrub(100);
    a.setStill?.(true);
    info.still_available = typeof a.setStill === "function";
    if (info.still_available) {
      await sleep(50);
      info.step_words = text("network-play");
      click("network-play");
      click("network-play");
      await sleep(200);
      info.reduced_motion_steps_one_second_a_press = built.second() === 102 && info.step_words === W.step;
      a.setStill(null);
    }

    scrub(130);
    await size(1024, 700);
    await sleep(500);
    info.pictures.push((await snap("network_1024"), "network_1024"));
    el("network-view-tab-links").click();
    await sleep(300);
    info.pictures.push((await snap("network_1024_2"), "network_1024_2"));
    await size(1440, 900);
    el("network-view-tab-tasks").click();
    await sleep(300);
    info.pictures.push((await snap("network_1440_2"), "network_1440_2"));
    el("network-view-tab-brain").click();

    // Back goes to the session's Summary.
    click("network-back");
    await until(() => a.screen() === "summary", 5000, "the Summary after Back");
    info.back_goes_to_summary = true;

    // The desk recording: no window had links.
    const deskDetail = await invoke("read_session", { id: desk.id });
    info.desk_lines_with_links = deskDetail.metrics.filter((line) => line.links).length;
    built = await open({ id: desk.id });
    info.desk_words = has("no-links") ? text("no-links") : "";
    info.desk_session_says_no_links = info.desk_lines_with_links === 0 && info.desk_words === W.no_links && !has("links-strip");
    info.desk_contrast = contrastAudit();
    info.pictures.push((await snap("network_desk_1440"), "network_desk_1440"));
    await size(1024, 700);
    info.pictures.push((await snap("network_desk_1024"), "network_desk_1024"));
    await size(1280, 800);
    a.go("start");
    return info;
  },
  180000,
);
