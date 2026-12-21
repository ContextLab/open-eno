// Checks of the screens' harness itself: that a picture of the window holds what CSS and
// WebGL drew, and that the page mounted the app.
import * as THREE from "../../vendor/three/build/three.module.js";
import { app, room, size, snap, webglWorks } from "./drive.js";
import { register } from "./run.js";

register("capture_probe", async () => {
  await size(1280, 800);
  const ground = document.createElement("div");
  ground.style.cssText = "position: fixed; inset: 0; background: #121826; z-index: 9999";
  const square = document.createElement("div");
  square.style.cssText = "position: absolute; left: 100px; top: 100px; width: 100px; height: 100px; background: #f2b33d";
  const canvas = document.createElement("canvas");
  canvas.style.cssText = "position: absolute; left: 400px; top: 100px; width: 640px; height: 480px";
  ground.append(square, canvas);
  document.body.append(ground);
  const info = { webgl: webglWorks(), inner: [innerWidth, innerHeight], room: await room() };
  let renderer = null;
  if (info.webgl) {
    renderer = new THREE.WebGLRenderer({ canvas, antialias: true });
    renderer.setPixelRatio(1);
    renderer.setSize(640, 480, false);
    renderer.setClearColor(new THREE.Color("#121826"), 1);
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(40, 640 / 480, 0.1, 50);
    camera.position.set(0, 0, 5);
    scene.add(new THREE.AmbientLight(0xffffff, 0.15));
    const light = new THREE.DirectionalLight(0xffffff, 1.1);
    light.position.set(2.5, 2, 3.5);
    scene.add(light);
    scene.add(
      new THREE.Mesh(
        new THREE.SphereGeometry(1, 64, 48),
        new THREE.MeshStandardMaterial({ color: "#a9c0ff", roughness: 0.55, metalness: 0.05 }),
      ),
    );
    renderer.render(scene, camera);
  }
  try {
    const shot = await snap("capture_probe", canvas);
    info.device_pixel_ratio = shot.device_pixel_ratio;
    info.picture = [shot.width, shot.height];
    info.canvas_region_colours = shot.region_colours;
  } finally {
    renderer?.dispose();
    ground.remove();
  }
  return info;
});

register("app_mounts", async () => ({ screen: app().screen() }));
