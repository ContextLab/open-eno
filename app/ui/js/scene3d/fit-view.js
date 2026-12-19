// The fit view: the head with the headset on it and a mark at each of the four contacts,
// coloured and shaped by the contact's state.
import * as THREE from "../../vendor/three/build/three.module.js";
import { WORDS } from "../wording.js";
import { createBrain } from "./brain.js";
import { createHead } from "./head.js";
import { createHeadset } from "./headset.js";
import { createStage } from "./stage.js";

/** The colour of each state, as the tokens give it. */
export function stateColours() {
  const style = getComputedStyle(document.documentElement);
  const read = (name, fallback) => style.getPropertyValue(name).trim() || fallback;
  return { good: read("--good", "#3ed6c8"), weak: read("--amber", "#f2b33d"), off: read("--off", "#ff6b6b"), none: "#6876a0" };
}

/** A flat mark for a state: a circle for good, a square for weak, a triangle for off, a ring for none. */
function markTexture(state, colour) {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 64;
  const c = canvas.getContext("2d");
  c.fillStyle = colour;
  c.strokeStyle = "#121826";
  c.lineWidth = 5;
  c.beginPath();
  if (state === "good") c.arc(32, 32, 24, 0, Math.PI * 2);
  else if (state === "weak") c.rect(9, 9, 46, 46);
  else if (state === "off") {
    c.moveTo(32, 6);
    c.lineTo(59, 56);
    c.lineTo(5, 56);
    c.closePath();
  } else c.arc(32, 32, 20, 0, Math.PI * 2);
  if (state === "good" || state === "weak" || state === "off") {
    c.stroke();
    c.fill();
  } else {
    c.lineWidth = 6;
    c.strokeStyle = colour;
    c.stroke();
  }
  const texture = new THREE.CanvasTexture(canvas);
  texture.needsUpdate = true;
  return texture;
}

const SENSORS = ["C3", "C4", "A1", "A2"];

/**
 * Put the fit view into `container`. `fit` is assets/fit.json. Options go to the stage
 * (`still`, `testable`, `size`, `pixelRatio`). Without WebGL the container holds one sentence
 * and the functions do nothing.
 */
export function createFitView(container, meshes, fit, opts = {}) {
  const stage = createStage(container, { label: WORDS.fit.view_label, ...opts });
  const sites = Object.fromEntries(fit.contacts.map((c) => [c.name, c]));
  if (!stage) {
    return {
      stage: null,
      sites,
      setContact() {},
      focus(sensor) {
        container.dataset.sensor = sensor;
      },
      reset() {
        delete container.dataset.sensor;
      },
      setHeadsetShown() {},
      dispose() {},
    };
  }
  createHead(stage, meshes);
  const brain = createBrain(stage, meshes);
  // The brain is only a hint here: the fit is about the headset.
  brain.mesh.material.transparent = true;
  brain.mesh.material.opacity = 0.35;
  brain.mesh.material.depthWrite = false;
  const headset = createHeadset(stage, fit);
  const colours = stateColours();
  const textures = Object.fromEntries(["good", "weak", "off", "none"].map((s) => [s, markTexture(s, colours[s])]));
  const marks = {};
  const labels = {};
  const layer = document.createElement("div");
  layer.className = "scene-labels";
  layer.setAttribute("aria-hidden", "true");
  container.append(layer);
  for (const name of SENSORS) {
    const site = sites[name];
    const material = new THREE.SpriteMaterial({ map: textures.none, depthTest: false, depthWrite: false, transparent: true });
    const sprite = new THREE.Sprite(material);
    sprite.position.set(site.p[0] + site.n[0] * 3, site.p[1] + site.n[1] * 3, site.p[2] + site.n[2] * 3);
    sprite.scale.set(17, 17, 1);
    sprite.renderOrder = 20;
    stage.scene.add(sprite);
    marks[name] = sprite;
    const label = document.createElement("span");
    label.className = "scene-label fit-label";
    label.textContent = WORDS.sensors[name];
    layer.append(label);
    labels[name] = label;
  }
  const placeLabels = () => {
    for (const name of SENSORS) {
      const site = sites[name];
      const at = stage.projectCss(marks[name].position.toArray());
      // A contact on the far side of the head keeps its mark and loses its name.
      labels[name].hidden = at.behind || !facing(site);

      // Beside the mark, never over it.
      labels[name].style.left = `${at.x + 26}px`;
      labels[name].style.top = `${at.y - 16}px`;
    }
  };
  const facing = (site) => {
    const eye = stage.camera.position;
    return (eye.x - site.p[0]) * site.n[0] + (eye.y - site.p[1]) * site.n[1] + (eye.z - site.p[2]) * site.n[2] > 0;
  };
  // A contact on the far side is seen through the head: smaller and fainter.
  stage.onBeforeRender(() => {
    for (const name of SENSORS) {
      const near = facing(sites[name]);
      marks[name].material.opacity = near ? 1 : 0.4;
      marks[name].scale.set(near ? 17 : 11, near ? 17 : 11, 1);
    }
  });
  stage.onAfterRender(placeLabels);
  stage.place([-0.55, 0.62, 0.38], 640, [0, -14, 2]);

  return {
    stage,
    sites,
    /** The state of each contact: `{ A2, A1, C4, C3 }` of `good`, `weak`, `off` or null. */
    setContact(states) {
      for (const name of SENSORS) {
        const state = states?.[name] ?? "none";
        marks[name].material.map = textures[state] ?? textures.none;
        marks[name].material.needsUpdate = true;
      }
      stage.invalidate();
    },
    /** Turn the view so that the contact of `sensor` faces the viewer. */
    focus(sensor) {
      const site = sites[sensor];
      if (!site) return;
      container.dataset.sensor = sensor;
      stage.lookFrom([site.n[0], site.n[1] + 0.25, site.n[2] + 0.15]);
    },
    reset() {
      delete container.dataset.sensor;
      stage.reset();
    },
    /** Show or hide the headset (the checks count the pixels it covers). */
    setHeadsetShown(shown) {
      headset.visible = Boolean(shown);
      stage.invalidate();
    },
    /** Where the mark of `sensor` is, in the stage's coordinates. */
    markPosition: (sensor) => marks[sensor].position.toArray(),
    dispose() {
      for (const texture of Object.values(textures)) texture.dispose();
      layer.remove();
      stage.dispose();
    },
  };
}
