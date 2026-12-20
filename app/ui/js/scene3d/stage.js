// The 3D stage: one canvas, a camera that turns about a point, and drawing on demand.
//
// Coordinates are millimetres with x across the head, y towards the face and z up, the
// space of assets/meshes.json. Nothing is drawn unless something changed: a change asks for
// one animation frame, and a hidden or covered window gets none, so the stage also draws
// once when the page becomes visible again. With `still` nothing moves on its own and no
// frame is asked for while nothing changes.
import * as THREE from "../../vendor/three/build/three.module.js";
import { WORDS } from "../wording.js";

/** The point the camera looks at: the middle of the head. */
export const HOME = [0, -8, 12];
const TURN_STEP = (10 * Math.PI) / 180;
const NEAR = 220;
const FAR = 1400;

/** Whether this web view gives a WebGL context that can be used (one may be handed out lost). */
export function webglUsable() {
  try {
    const probe = document.createElement("canvas");
    const gl = probe.getContext("webgl2") ?? probe.getContext("webgl");
    return gl !== null && !gl.isContextLost() && gl.getShaderPrecisionFormat(gl.VERTEX_SHADER, gl.HIGH_FLOAT) !== null;
  } catch {
    return false;
  }
}

let alwaysTestable = false;
/** Make every stage keep its drawing buffer, so that the self-test can read its pixels. */
export function keepDrawingBuffers(on) {
  alwaysTestable = Boolean(on);
}

function sayNo3d(container) {
  const note = document.createElement("p");
  note.className = "scene-message";
  note.dataset.role = "no-3d";
  note.textContent = WORDS.no_3d;
  container.append(note);
}

/**
 * The stages that exist now, oldest first: the views a check can reach without their screens.
 * Kept only in a self-test page (its `<html>` says so); in the app's own page it stays empty.
 */
export const liveStages = new Set();
const SELFTEST = document.documentElement.hasAttribute("data-selftest");

/**
 * Put a stage into `container`. Returns null without WebGL, after putting one sentence in
 * the container. Options: `still` (nothing moves on its own), `testable` (the drawing buffer
 * is kept, so `pixels()` can read it), `label` (what a screen reader says for the canvas),
 * `size` ([width, height] in pixels, for a canvas that does not follow its container) and
 * `pixelRatio`.
 */
export function createStage(container, { still = false, testable = false, label = "", size = null, pixelRatio = null } = {}) {
  container.classList.add("scene3d");
  testable = testable || alwaysTestable;
  if (!webglUsable()) {
    sayNo3d(container);
    return null;
  }
  let renderer;
  try {
    renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false, preserveDrawingBuffer: testable });
  } catch {
    sayNo3d(container);
    return null;
  }
  const canvas = renderer.domElement;
  canvas.className = "scene-canvas";
  canvas.tabIndex = 0;
  canvas.dataset.role = "scene-canvas";
  canvas.setAttribute("role", "img");
  if (label) canvas.setAttribute("aria-label", label);
  renderer.setPixelRatio(pixelRatio ?? Math.min(window.devicePixelRatio || 1, 2));
  renderer.setClearColor(new THREE.Color("#121826"), 1);
  container.prepend(canvas);

  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(30, 1, 10, 4000);
  camera.up.set(0, 0, 1);
  scene.add(new THREE.AmbientLight(0xffffff, 0.42));
  const key = new THREE.DirectionalLight(0xffffff, 0.6);
  scene.add(key);
  const fill = new THREE.DirectionalLight(0xa9c0ff, 0.22);
  scene.add(fill);

  // The camera: a direction from the target (azimuth about z, elevation above the horizon)
  // and a distance.
  const view = { azimuth: 0, elevation: 0, distance: 620, target: new THREE.Vector3(...HOME) };
  let home = { ...view, target: view.target.clone() };
  const frameFns = new Set();
  const afterFns = new Set();
  const beforeFns = new Set();
  let alive = true;
  let asked = 0;
  let requested = 0;
  let frames = 0;
  let isStill = still;
  let lost = false;
  let lastTime = 0;

  function applyView() {
    const ce = Math.cos(view.elevation);
    camera.position.set(
      view.target.x + view.distance * ce * Math.sin(view.azimuth),
      view.target.y + view.distance * ce * Math.cos(view.azimuth),
      view.target.z + view.distance * Math.sin(view.elevation),
    );
    camera.lookAt(view.target);
    // The lights travel with the camera, so the side that is looked at is lit.
    key.position.copy(camera.position).add(new THREE.Vector3(-180, 0, 260));
    fill.position.copy(camera.position).add(new THREE.Vector3(260, 0, -120));
    camera.updateMatrixWorld();
  }

  function fit() {
    const width = size ? size[0] : container.clientWidth;
    const height = size ? size[1] : container.clientHeight;
    if (!width || !height) return;
    renderer.setSize(width, height, Boolean(size));
    if (size) {
      canvas.style.width = `${width}px`;
      canvas.style.height = `${height}px`;
    }
    camera.aspect = width / height;
    camera.updateProjectionMatrix();
  }

  // A view on a tab that is not shown draws nothing; it draws once when its tab is chosen.
  const away = () => Boolean(container.closest(".is-away"));
  let waiting = false;

  function draw(time = performance.now(), forced = false) {
    if (!alive || lost) return;
    if (!forced && away()) {
      waiting = true;
      return;
    }
    waiting = false;
    const dt = Math.min(0.1, Math.max(0, (time - lastTime) / 1000));
    lastTime = time;
    if (!isStill) for (const fn of frameFns) fn(dt, time / 1000);
    applyView();
    for (const fn of beforeFns) fn();
    renderer.render(scene, camera);
    frames += 1;
    for (const fn of afterFns) fn();
  }

  /** Ask for one animation frame in which to draw, unless one is already asked for. */
  function invalidate() {
    if (!alive || asked) return;
    // A hidden window gets no animation frames: none is asked for. Becoming visible draws.
    if (document.visibilityState !== "visible") return;
    if (away()) {
      waiting = true;
      return;
    }
    requested += 1;
    asked = requestAnimationFrame((time) => {
      asked = 0;
      draw(time);
      // Things that move on their own keep the frames coming, unless the stage is still.
      if (!isStill && frameFns.size > 0 && document.visibilityState === "visible") invalidate();
    });
  }

  const observer = size ? null : new ResizeObserver(() => {
    fit();
    invalidate();
  });
  observer?.observe(container);
  fit();

  const onVisible = () => {
    if (document.visibilityState === "visible") {
      draw();
      invalidate();
    }
  };
  document.addEventListener("visibilitychange", onVisible);
  const onShown = () => {
    if (!alive || away()) return;
    fit();
    draw();
    invalidate();
  };
  document.addEventListener("tab-shown", onShown);

  // Turning and zooming: drag, scroll, and the keys when the canvas has the focus.
  const turn = (dAzimuth, dElevation) => {
    view.azimuth += dAzimuth;
    view.elevation = Math.max(-1.35, Math.min(1.35, view.elevation + dElevation));
    invalidate();
  };
  const zoom = (factor) => {
    view.distance = Math.max(NEAR, Math.min(FAR, view.distance * factor));
    invalidate();
  };
  let drag = null;
  // One pointer turns the view: the main button of a mouse, or the first finger. A second
  // finger, or another button, starts nothing and moves nothing.
  const onDown = (e) => {
    if (drag || e.button !== 0 || e.isPrimary === false) return;
    drag = { id: e.pointerId, x: e.clientX, y: e.clientY };
    canvas.setPointerCapture?.(e.pointerId);
  };
  const onMove = (e) => {
    if (!drag || e.pointerId !== drag.id) return;
    // The head follows the pointer, as a thing that is held does: a drag to the right
    // brings the side under the pointer to the right, a drag upwards tips the top away.
    turn((e.clientX - drag.x) * 0.008, (e.clientY - drag.y) * 0.008);
    drag = { id: drag.id, x: e.clientX, y: e.clientY };
  };
  const onUp = (e) => {
    if (drag && e.pointerId === drag.id) drag = null;
  };
  const onWheel = (e) => {
    e.preventDefault();
    zoom(e.deltaY > 0 ? 1.08 : 1 / 1.08);
  };
  const onKey = (e) => {
    const keys = {
      ArrowLeft: () => turn(-TURN_STEP, 0),
      ArrowRight: () => turn(TURN_STEP, 0),
      // Each arrow turns the way a drag in its direction does.
      ArrowUp: () => turn(0, -TURN_STEP),
      ArrowDown: () => turn(0, TURN_STEP),
      "+": () => zoom(1 / 1.15),
      "=": () => zoom(1 / 1.15),
      "-": () => zoom(1.15),
      0: () => stage.reset(),
    };
    const act = keys[e.key];
    if (!act) return;
    e.preventDefault();
    act();
  };
  const onLost = (e) => {
    e.preventDefault();
    lost = true;
    canvas.hidden = true;
    if (!container.querySelector(".scene-message")) sayNo3d(container);
  };
  canvas.addEventListener("pointerdown", onDown);
  canvas.addEventListener("pointermove", onMove);
  canvas.addEventListener("pointerup", onUp);
  canvas.addEventListener("pointercancel", onUp);
  canvas.addEventListener("lostpointercapture", onUp);
  canvas.addEventListener("wheel", onWheel, { passive: false });
  canvas.addEventListener("keydown", onKey);
  canvas.addEventListener("webglcontextlost", onLost);

  const stage = {
    /** A point 60 mm from the centre of the view towards the camera: on the side looked at. */
    nearPoint() {
      const forward = camera.getWorldDirection(new THREE.Vector3());
      const p = camera.position.clone().add(forward.multiplyScalar(view.distance - 60));
      return [p.x, p.y, p.z];
    },
    scene,
    camera,
    canvas,
    container,
    THREE,
    get still() {
      return isStill;
    },
    /** Stop, or allow again, everything that moves on its own. */
    setStill(next) {
      isStill = Boolean(next);
      invalidate();
    },
    /**
     * Put the camera `distance` mm from `target` along `direction` ([x, y, z], from the target
     * towards the camera), and make that the view `reset()` goes back to.
     */
    place(direction, distance, target = HOME) {
      const d = new THREE.Vector3(...direction).normalize();
      view.azimuth = Math.atan2(d.x, d.y);
      view.elevation = Math.asin(Math.max(-1, Math.min(1, d.z)));
      view.distance = distance;
      view.target.set(...target);
      home = { ...view, target: view.target.clone() };
      applyView();
      invalidate();
    },
    /** Turn the camera to look from `direction`, keeping the distance and the target. */
    lookFrom(direction) {
      const d = new THREE.Vector3(...direction).normalize();
      view.azimuth = Math.atan2(d.x, d.y);
      view.elevation = Math.asin(Math.max(-1, Math.min(1, d.z)));
      applyView();
      invalidate();
    },
    reset() {
      Object.assign(view, { azimuth: home.azimuth, elevation: home.elevation, distance: home.distance });
      view.target.copy(home.target);
      applyView();
      invalidate();
    },
    /** The camera's direction and distance now, for the checks. */
    view: () => ({ azimuth: view.azimuth, elevation: view.elevation, distance: view.distance }),
    invalidate,
    /** Draw at once, outside any animation frame. */
    renderNow() {
      fit();
      draw(performance.now(), true);
    },
    /** Where a point lands on the canvas, in the pixels of the drawing buffer from its top-left corner. */
    project([x, y, z]) {
      applyView();
      const p = new THREE.Vector3(x, y, z).project(camera);
      const w = renderer.domElement.width;
      const h = renderer.domElement.height;
      return { x: ((p.x + 1) / 2) * w, y: ((1 - p.y) / 2) * h, behind: p.z > 1 || p.z < -1 };
    },
    /** The same in CSS pixels of the container, for labels laid over the canvas. */
    projectCss(point) {
      const p = stage.project(point);
      const ratio = renderer.domElement.width / (canvas.clientWidth || renderer.domElement.width);
      return { x: p.x / ratio, y: p.y / ratio, behind: p.behind };
    },
    /** The drawn picture: `width`, `height` and RGBA `data` from the top row down. Needs `testable`. */
    pixels() {
      if (!testable) throw new Error("the stage was not made testable");
      const gl = renderer.getContext();
      const width = gl.drawingBufferWidth;
      const height = gl.drawingBufferHeight;
      const raw = new Uint8Array(width * height * 4);
      gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, raw);
      const data = new Uint8Array(raw.length);
      const row = width * 4;
      for (let y = 0; y < height; y += 1) data.set(raw.subarray((height - 1 - y) * row, (height - y) * row), y * row);
      return { width, height, data };
    },
    /** Call `fn(dt, t)` before each frame is drawn, for things that move on their own. */
    onFrame(fn) {
      frameFns.add(fn);
      invalidate();
      return () => frameFns.delete(fn);
    },
    /** Call `fn()` before each frame is drawn, with the camera in place (still or not). */
    onBeforeRender(fn) {
      beforeFns.add(fn);
      return () => beforeFns.delete(fn);
    },
    /** Call `fn()` after each frame was drawn (labels laid over the canvas follow the camera). */
    onAfterRender(fn) {
      afterFns.add(fn);
      return () => afterFns.delete(fn);
    },
    /** Animation frames asked for and frames drawn so far. */
    counts: () => ({ requested, frames, waiting }),
    lost: () => lost,
    dispose() {
      alive = false;
      liveStages.delete(stage);
      if (asked) cancelAnimationFrame(asked);
      observer?.disconnect();
      document.removeEventListener("visibilitychange", onVisible);
      document.removeEventListener("tab-shown", onShown);
      scene.traverse((object) => {
        object.geometry?.dispose?.();
        const materials = [].concat(object.material ?? []);
        for (const material of materials) material.dispose?.();
      });
      renderer.dispose();
      renderer.forceContextLoss();
      canvas.remove();
    },
  };
  applyView();
  invalidate();
  if (SELFTEST) liveStages.add(stage);
  return stage;
}
