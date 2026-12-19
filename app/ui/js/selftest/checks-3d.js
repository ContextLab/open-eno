// Check that the 3D library draws in this web view: a lit sphere inside a fainter, see-through
// one (the glass-head case), rendered for two seconds, measured from its pixels and saved.
import * as THREE from "../../vendor/three/build/three.module.js";
import { expect, invoke, register } from "./run.js";

const WIDTH = 640;
const HEIGHT = 480;
const GROUND = [0x12, 0x18, 0x26];

register("three_renders", async () => {
  // Asked of a canvas of its own first, so a web view with no WebGL is reported as that.
  const probe = document.createElement("canvas");
  const probeGl = probe.getContext("webgl2") ?? probe.getContext("webgl");
  // A context can be handed out and be lost at once (seen on a machine with no GPU): its
  // calls then return null.
  const webgl =
    probeGl !== null &&
    !probeGl.isContextLost() &&
    probeGl.getShaderPrecisionFormat(probeGl.VERTEX_SHADER, probeGl.HIGH_FLOAT) !== null;
  expect(webgl, "this web view gives no usable WebGL context", {
    webgl_available: false,
    context_given: probeGl !== null,
  });

  const canvas = document.createElement("canvas");
  canvas.style.cssText = "position: fixed; left: 0; top: 0";
  document.body.appendChild(canvas);
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, preserveDrawingBuffer: true });
  renderer.setPixelRatio(1);
  renderer.setSize(WIDTH, HEIGHT, false);
  renderer.setClearColor(new THREE.Color("#121826"), 1);

  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(40, WIDTH / HEIGHT, 0.1, 50);
  camera.position.set(0, 0, 5);
  scene.add(new THREE.AmbientLight(0xffffff, 0.15));
  const light = new THREE.DirectionalLight(0xffffff, 1.1);
  scene.add(light);
  scene.add(
    new THREE.Mesh(
      new THREE.SphereGeometry(1, 64, 48),
      new THREE.MeshStandardMaterial({ color: "#a9c0ff", roughness: 0.55, metalness: 0.05 }),
    ),
  );
  scene.add(
    new THREE.Mesh(
      new THREE.SphereGeometry(1.6, 64, 48),
      new THREE.MeshStandardMaterial({ color: "#a9b4d0", transparent: true, opacity: 0.18, depthWrite: false }),
    ),
  );

  // Two seconds of animation frames. A hidden or covered window gets none, so the wait is
  // also ended by a timer; the picture is then still drawn below, outside any frame.
  let frames = 0;
  const started = performance.now();
  await new Promise((done) => {
    let over = false;
    const end = () => {
      if (!over) {
        over = true;
        done();
      }
    };
    setTimeout(end, 2500);
    const frame = (now) => {
      if (over) return;
      const t = (now - started) / 1000;
      light.position.set(3 * Math.cos(t * 2), 2, 3 * Math.sin(t * 2) + 2.5);
      renderer.render(scene, camera);
      frames += 1;
      if (now - started < 2000) requestAnimationFrame(frame);
      else end();
    };
    requestAnimationFrame(frame);
  });
  // One last frame with the light in a fixed place, so the saved picture is always the same view.
  light.position.set(2.5, 2, 3.5);
  renderer.render(scene, camera);

  const gl = renderer.getContext();
  const pixels = new Uint8Array(WIDTH * HEIGHT * 4);
  gl.readPixels(0, 0, WIDTH, HEIGHT, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
  let lit = 0;
  let ground = 0;
  const colours = new Set();
  for (let i = 0; i < pixels.length; i += 4) {
    const d = [0, 1, 2].map((c) => pixels[i + c] - GROUND[c]);
    if (d.some((x) => x > 40)) lit += 1;
    if (d.every((x) => Math.abs(x) <= 4)) ground += 1;
    colours.add((pixels[i] << 16) | (pixels[i + 1] << 8) | pixels[i + 2]);
  }
  const total = WIDTH * HEIGHT;
  const debug = gl.getExtension("WEBGL_debug_renderer_info");
  const info = {
    webgl_available: true,
    webgl_version: gl.getParameter(gl.VERSION),
    renderer: debug ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL) : null,
    max_texture_size: gl.getParameter(gl.MAX_TEXTURE_SIZE),
    frames_in_2s: frames,
    lit_fraction: Math.round((lit / total) * 1000) / 1000,
    background_fraction: Math.round((ground / total) * 1000) / 1000,
    distinct_colours: colours.size,
  };
  info.png_bytes = await invoke("selftest_save_png", { name: "scene", dataUrl: canvas.toDataURL("image/png") });
  // Does a picture the web view takes of itself include what WebGL drew? Counted, not assumed:
  // the distinct colours inside the canvas's place in the picture.
  const box = canvas.getBoundingClientRect();
  info.canvas_box = [box.left, box.top, box.width, box.height].map(Math.round);
  info.window = [window.innerWidth, window.innerHeight, window.devicePixelRatio];
  try {
    info.snapshot = await invoke("selftest_snapshot", {
      name: "scene_snapshot",
      region: [
        box.left / window.innerWidth,
        box.top / window.innerHeight,
        box.width / window.innerWidth,
        box.height / window.innerHeight,
      ],
    });
  } catch (error) {
    info.snapshot_error = String(error?.message ?? error);
  }
  renderer.dispose();
  canvas.remove();
  expect(info.lit_fraction > 0.05 && info.distinct_colours > 200, "the scene is blank or flat", info);
  return info;
});
