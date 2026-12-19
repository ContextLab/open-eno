// The 3D stage with the glass head and the brain: drawn, measured from its pixels, and
// pictured.
import { createBrain } from "../scene3d/brain.js";
import { createHead } from "../scene3d/head.js";
import { loadMeshes } from "../scene3d/meshes.js";
import { createStage } from "../scene3d/stage.js";
import { WORDS } from "../wording.js";
import { press, size, snap } from "./drive.js";
import { register, sleep } from "./run.js";

const GROUND = [0x12, 0x18, 0x26];

/** A place for a stage of a fixed size, over the page. */
export function testBox(width = 640, height = 480) {
  const box = document.createElement("div");
  box.style.cssText = `position: fixed; left: 0; top: 0; width: ${width}px; height: ${height}px; z-index: 9999; background: #121826`;
  document.body.append(box);
  return box;
}

/** How much of a picture is lit, how much is the ground, and how many colours it has. */
export function measure({ data }) {
  let lit = 0;
  let ground = 0;
  const colours = new Set();
  for (let i = 0; i < data.length; i += 4) {
    const d = [0, 1, 2].map((c) => data[i + c] - GROUND[c]);
    if (d.some((x) => x > 40)) lit += 1;
    if (d.every((x) => Math.abs(x) <= 4)) ground += 1;
    colours.add((data[i] << 16) | (data[i + 1] << 8) | data[i + 2]);
  }
  const total = data.length / 4;
  return {
    lit_fraction: Math.round((lit / total) * 1000) / 1000,
    background_fraction: Math.round((ground / total) * 1000) / 1000,
    distinct_colours: colours.size,
  };
}

/** Count the animation frames asked for while `fn` runs. */
export async function countingFrames(fn) {
  const real = window.requestAnimationFrame;
  let asked = 0;
  window.requestAnimationFrame = (callback) => {
    asked += 1;
    return real.call(window, callback);
  };
  try {
    await fn();
  } finally {
    window.requestAnimationFrame = real;
  }
  return asked;
}

register(
  "stage_head_brain",
  async () => {
    await size(1280, 800);
    const box = testBox();
    const stage = createStage(box, { still: true, testable: true, size: [640, 480], pixelRatio: 1 });
    if (!stage) {
      const info = { webgl_available: false, no_3d_sentence_shown: box.textContent.trim() === WORDS.no_3d };
      box.remove();
      return info;
    }
    try {
      const meshes = await loadMeshes();
      createHead(stage, meshes);
      const brain = createBrain(stage, meshes);
      stage.place([-0.62, 0.68, 0.22], 640);
      // Nothing changes from here on: a still stage asks for no frame.
      await sleep(400);
      const asked = await countingFrames(() => sleep(1000));
      const before = stage.counts().frames;
      stage.renderNow();
      const drawnAtOnce = stage.counts().frames === before + 1;
      const info = { webgl_available: true, ...measure(stage.pixels()) };
      info.drawn_outside_an_animation_frame = drawnAtOnce && info.lit_fraction > 0.05;
      info.frames_requested_while_still = asked;
      info.point_in_brain_is_inside = brain.inside([-40, -20, 30]);
      info.point_in_brain_with_room = brain.inside([-40, -20, 30], 4);
      info.point_at_scalp_is_inside = brain.inside([-66.69, -11.56, 65.47]);
      info.point_between_the_halves_is_inside = brain.inside([0, -20, 20]);
      info.point_above_the_head_is_inside = brain.inside([0, 0, 140]);
      const shot = await snap("stage_head_brain", stage.canvas);
      info.picture = [shot.width, shot.height, shot.region_colours];
      const azimuth = stage.view().azimuth;
      stage.canvas.focus();
      await press("right");
      info.arrow_key_turned_the_view = Math.abs(stage.view().azimuth - azimuth) > 0.1;
      info.canvas_had_focus = document.activeElement === stage.canvas;
      return info;
    } finally {
      stage.dispose();
      box.remove();
    }
  },
  60000,
);
