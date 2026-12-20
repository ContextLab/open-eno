// The surface of the brain as the brain view draws it: at each point of the picture only the
// nearest part of the surface may show. The brain is drawn see-through, so a part behind the
// nearest one that is blended in as well shows as a patch of another shade. The check draws
// the brain alone as the view draws it and as a solid shape, works out from the solid picture
// what one see-through layer over the ground gives, and counts the points that differ.
import { createAreasView } from "../scene3d/areas-view.js";
import { loadJson, loadMeshes } from "../scene3d/meshes.js";
import { WORDS } from "../wording.js";
import { testBox } from "./checks-screens-3d.js";
import { size, snap } from "./drive.js";
import { register } from "./run.js";

const GROUND = [0x12, 0x18, 0x26];
const OPACITY = 0.62;
const FAR_OFF = 12;
const VIEWS = { default: null, front: [0, 1, 0], side: [-1, 0, 0.001], top: [0, 0.08, 1], back: [0, -1, 0.001] };

function compare(asDrawn, solid) {
  let inside = 0;
  let wrong = 0;
  let worst = 0;
  for (let i = 0; i < solid.data.length; i += 4) {
    if ([0, 1, 2].every((c) => Math.abs(solid.data[i + c] - GROUND[c]) <= 2)) continue;
    inside += 1;
    let off = 0;
    for (let c = 0; c < 3; c += 1) {
      const one = OPACITY * solid.data[i + c] + (1 - OPACITY) * GROUND[c];
      off = Math.max(off, Math.abs(asDrawn.data[i + c] - one));
    }
    worst = Math.max(worst, off);
    if (off > FAR_OFF) wrong += 1;
  }
  return { points_inside_the_outline: inside, points_with_more_than_one_layer: wrong, share: inside ? wrong / inside : null, worst: Math.round(worst) };
}

register(
  "brain_surface",
  async () => {
    await size(1280, 800);
    const box = testBox(640, 480);
    const [meshes, areas] = await Promise.all([loadMeshes(), loadJson("areas-display.json")]);
    const view = createAreasView(box, meshes, areas, { still: true, testable: true, size: [640, 480], pixelRatio: 2 });
    if (!view.stage) {
      const info = { webgl_available: false, no_3d_sentence_shown: box.textContent.includes(WORDS.no_3d) };
      box.remove();
      return info;
    }
    try {
      const info = { webgl_available: true, views: {}, pictures: [] };
      for (const [name, direction] of Object.entries(VIEWS)) {
        if (direction) view.stage.lookFrom(direction);
        else view.stage.reset();
        view.show("surface");
        view.stage.renderNow();
        const asDrawn = view.stage.pixels();
        const shot = await snap(`surface_${name}`, view.stage.canvas);
        info.pictures.push([`surface_${name}`, shot.width, shot.height]);
        view.show("brain");
        view.stage.renderNow();
        const solid = view.stage.pixels();
        info.views[name] = compare(asDrawn, solid);
        info.views[name].size = [solid.width, solid.height];
      }
      view.show("all");
      return info;
    } finally {
      view.dispose();
      box.remove();
    }
  },
  90000,
);
