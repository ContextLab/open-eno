// The brain view: five areas as nodes inside the brain, each area's part of the surface
// softly shaded, and the links between sensors as strands inside the brain.
import * as THREE from "../../vendor/three/build/three.module.js";
import { areaName, WORDS } from "../wording.js";
import { createBrain } from "./brain.js";
import { createHead } from "./head.js";
import { fibres, linkEnds } from "./links.js";
import { bytesOf } from "./meshes.js";
import { rampColour, shareOnRamp } from "./ramp.js";
import { createStage } from "./stage.js";

/** The light one strand adds where it is drawn; strands that cross add up. */
const STRAND = [0.3, 0.35, 0.46];
const NODE_REST = [0x6b, 0x78, 0xa3];
const BRAIN_OPACITY = 0.62;

/** How bright a link of `value` is drawn, from 0.4 to 1. */
export const linkBrightness = (value) => 0.4 + 0.6 * Math.min(1, Math.abs(value ?? 0) / 0.5);

/**
 * Put the brain view into `container`. `areas` is assets/areas-display.json. Options go to
 * the stage. Without WebGL the container holds one sentence and the functions do nothing.
 */
export function createAreasView(container, meshes, areas, opts = {}) {
  const stage = createStage(container, { label: WORDS.brain.view_label, ...opts });
  const list = areas.areas;
  const selectFns = new Set();
  let selected = null;
  if (!stage) {
    return {
      stage: null,
      setValues() {},
      setLinksShown() {},
      select(id) {
        selected = id;
        for (const fn of selectFns) fn(id);
      },
      onSelect(fn) {
        selectFns.add(fn);
        return () => selectFns.delete(fn);
      },
      fibreCheck: () => ({ points: 0, outside: 0 }),
      show() {},
      nodePosition: () => null,
      dispose() {},
    };
  }
  const head = createHead(stage, meshes, { strength: 0.55 });
  const brain = createBrain(stage, meshes);
  brain.setLook(BRAIN_OPACITY);
  const weights = bytesOf(areas.shade);

  // Nodes: one ball for each area, in front of everything so that its colour is the ramp's.
  const nodes = list.map((area) => {
    const material = new THREE.MeshBasicMaterial({
      color: new THREE.Color(...NODE_REST.map((c) => c / 255)),
      depthTest: false,
      // Drawn with the see-through things, so that its place in the order of drawing holds.
      transparent: true,
    });
    const ball = new THREE.Mesh(new THREE.SphereGeometry(1, 24, 16), material);
    ball.position.set(...area.node);
    ball.scale.setScalar(5);
    ball.renderOrder = 12;
    stage.scene.add(ball);
    return { ball, shown: null, wanted: null };
  });
  // A ring round the selected node.
  const ring = new THREE.Mesh(
    new THREE.RingGeometry(1.25, 1.5, 40),
    new THREE.MeshBasicMaterial({ color: 0xffffff, depthTest: false, transparent: true, side: THREE.DoubleSide }),
  );
  ring.renderOrder = 13;
  ring.visible = false;
  stage.scene.add(ring);

  // Links: one bundle of strands for each pair of sensors.
  const ends = linkEnds(list);
  const byId = Object.fromEntries(list.map((a) => [a.id, a]));
  const bundles = ends.map(([a, b]) => {
    const made = fibres(byId[a].node, byId[b].node, brain);
    const segments = made.strands * (made.per - 1);
    const positions = new Float32Array(segments * 6);
    const along = new Float32Array(segments * 2);
    let at = 0;
    for (let s = 0; s < made.strands; s += 1) {
      for (let i = 0; i + 1 < made.per; i += 1) {
        const p = (s * made.per + i) * 3;
        positions.set(made.points.subarray(p, p + 6), at * 6);
        along[at * 2] = i / (made.per - 1);
        along[at * 2 + 1] = (i + 1) / (made.per - 1);
        at += 1;
      }
    }
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
    geometry.setAttribute("color", new THREE.BufferAttribute(new Float32Array(segments * 6).fill(1), 3));
    const material = new THREE.LineBasicMaterial({
      vertexColors: true,
      transparent: true,
      opacity: 1,
      depthTest: false,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
    });
    const lines = new THREE.LineSegments(geometry, material);
    lines.renderOrder = 10;
    lines.visible = false;
    stage.scene.add(lines);
    return { made, lines, along, brightness: 0, wanted: 0 };
  });

  const labels = document.createElement("div");
  labels.className = "scene-labels";
  container.append(labels);
  const names = list.map((area) => {
    const label = document.createElement("button");
    label.type = "button";
    label.className = "scene-label areas-label";
    label.dataset.role = `area-label-${area.id}`;
    label.textContent = areaName(area.id);
    label.addEventListener("click", () => view.select(selected === area.id ? null : area.id));
    labels.append(label);
    return label;
  });
  // Each name stands clear of the brain, on the side its node is seen on, with a thin line
  // to the node. The places are worked out on the screen after each frame, so the names stay
  // clear however the view is turned.
  // The page's own parser makes the drawing, so that no address of a namespace is written here.
  const holder = document.createElement("div");
  holder.innerHTML = `<svg class="areas-leads" aria-hidden="true">${list.map(() => "<line></line>").join("")}</svg>`;
  const leads = holder.firstElementChild;
  const leadLines = [...leads.querySelectorAll("line")];
  const halves = [];
  container.insertBefore(leads, labels);
  const BRAIN_MIDDLE = [0, -20, 18];
  stage.onAfterRender(() => {
    const width = container.clientWidth;
    const height = container.clientHeight;
    const c = stage.projectCss(BRAIN_MIDDLE);
    const up = stage.projectCss([BRAIN_MIDDLE[0], BRAIN_MIDDLE[1], BRAIN_MIDDLE[2] + 100]);
    const perMm = Math.hypot(up.x - c.x, up.y - c.y) / 100 || 1;
    const reach = Math.max(60, 92 * Math.max(perMm, 0.6) + 26);
    const placed = list.map((area, i) => {
      const n = stage.projectCss(area.node);
      let dx = n.x - c.x;
      let dy = n.y - c.y;
      const far = Math.hypot(dx, dy);
      if (area.sensor === null || far < 10) {
        dx = 0;
        dy = -1;
      } else {
        dx /= far;
        dy /= far;
      }
      // The outer names go out to the sides more than up or down.
      const side = area.sensor === null ? 0 : dx < 0 ? -1 : 1;
      return { i, n, side, x: c.x + (side === 0 ? 0 : side * Math.max(Math.abs(dx), 0.75)) * reach * 1.12, y: c.y + dy * reach * (side === 0 ? 1.05 : 0.8) };
    });
    for (const side of [-1, 1]) {
      const column = placed.filter((p) => p.side === side).sort((a, b) => a.y - b.y);
      for (let k = 1; k < column.length; k += 1) {
        if (column[k].y - column[k - 1].y < 30) column[k].y = column[k - 1].y + 30;
      }
    }
    for (const p of placed) {
      const label = names[p.i];
      // A name stays whole inside the view: its middle keeps half its own width from the
      // edges. The width is measured once (the words do not change).
      if (!halves[p.i]) halves[p.i] = label.offsetWidth / 2;
      const half = halves[p.i] || 40;
      // A name at a side begins (or ends) at its place; one over the head is centred on it.
      const before = (p.side < 0 ? 2 * half : p.side > 0 ? 0 : half) + 4;
      const after = (p.side > 0 ? 2 * half : p.side < 0 ? 0 : half) + 4;
      const x = Math.max(before, Math.min(width - after, p.x));
      const y = Math.max(14, Math.min(height - 14, p.y));
      label.style.left = `${x}px`;
      label.style.top = `${y}px`;
      label.dataset.side = p.side < 0 ? "before" : p.side > 0 ? "after" : "over";
      const line = leadLines[p.i];
      line.setAttribute("x1", p.n.x);
      line.setAttribute("y1", p.n.y);
      line.setAttribute("x2", x);
      line.setAttribute("y2", y);
    }
  });
  stage.onBeforeRender(() => {
    if (ring.visible) ring.quaternion.copy(stage.camera.quaternion);
  });

  let linksOn = true;
  let what = "all";
  let stopFrames = null;

  function paintStrands(bundle, time) {
    const colours = bundle.lines.geometry.attributes.color;
    const still = stage.still || time === null;
    for (let i = 0; i < bundle.along.length; i += 1) {
      // A slow light travels along each bundle, unless the view is still.
      const glow = still ? 1 : 0.72 + 0.28 * Math.sin((bundle.along[i] * 2 - time * 0.9) * Math.PI);
      const level = bundle.brightness * glow;
      colours.array[i * 3] = STRAND[0] * level;
      colours.array[i * 3 + 1] = STRAND[1] * level;
      colours.array[i * 3 + 2] = STRAND[2] * level;
    }
    colours.needsUpdate = true;
  }

  function paintNode(node, t) {
    const v = node.shown;
    const colour = v === null ? NODE_REST : rampColour(v);
    node.ball.material.color.setRGB(colour[0] / 255, colour[1] / 255, colour[2] / 255);
    // Nodes swell and settle slightly, unless the view is still.
    const breath = stage.still || t === null ? 1 : 1 + 0.04 * Math.sin(t * 1.7 + node.ball.position.x * 0.05);
    node.ball.scale.setScalar((v === null ? 4 : 4.5 + 6 * v) * breath);
  }

  function shade() {
    const colours = nodes.map((n) => (n.shown === null ? [0, 0, 0] : rampColour(n.shown).map((c) => c / 255)));
    const strengths = nodes.map((n) => (n.shown === null ? 0 : 0.32));
    brain.shade(weights, colours, strengths);
  }

  function apply(time) {
    for (const node of nodes) paintNode(node, time);
    for (const bundle of bundles) {
      bundle.lines.visible = linksOn && bundle.brightness > 0.001 && what !== "brain";
      if (bundle.lines.visible) paintStrands(bundle, time);
    }
    const chosen = selected === null ? -1 : list.findIndex((a) => a.id === selected);
    ring.visible = chosen >= 0 && what === "all";
    if (ring.visible) {
      ring.position.copy(nodes[chosen].ball.position);
      ring.scale.setScalar(nodes[chosen].ball.scale.x);
    }
  }

  /** Move what is shown towards what is wanted; true while something still moves. */
  function ease(dt) {
    let moving = false;
    const step = Math.min(1, dt * 5);
    for (const node of nodes) {
      if (node.wanted === null || node.shown === null) {
        node.shown = node.wanted;
        continue;
      }
      if (Math.abs(node.wanted - node.shown) > 0.004) {
        node.shown += (node.wanted - node.shown) * step;
        moving = true;
      } else node.shown = node.wanted;
    }
    for (const bundle of bundles) {
      if (Math.abs(bundle.wanted - bundle.brightness) > 0.01) {
        bundle.brightness += (bundle.wanted - bundle.brightness) * step;
        moving = true;
      } else bundle.brightness = bundle.wanted;
    }
    return moving;
  }

  let shadeDue = false;
  function frames() {
    if (stopFrames || stage.still) return;
    stopFrames = stage.onFrame((dt, t) => {
      const moving = ease(dt);
      if (moving || shadeDue) {
        shade();
        shadeDue = moving;
      }
      apply(t);
    });
  }

  function atOnce() {
    for (const node of nodes) node.shown = node.wanted;
    for (const bundle of bundles) bundle.brightness = bundle.wanted;
    shade();
    apply(null);
    stage.invalidate();
  }

  const view = {
    stage,
    /**
     * `shares`: the share of the band in each area (five numbers) or null for no values;
     * `links`: `{ shown, values }` as `heldLinks` gives them, or null. With `at_once`, or
     * when the view is still, the change is not eased.
     */
    setValues({ shares, links }, at_once = false) {
      nodes.forEach((node, i) => (node.wanted = shares ? shareOnRamp(shares[i]) : null));
      bundles.forEach((bundle, i) => (bundle.wanted = links?.shown?.[i] ? linkBrightness(links.values?.[i]) : 0));
      if (at_once || stage.still) {
        atOnce();
      } else {
        shadeDue = true;
        frames();
        stage.invalidate();
      }
    },
    setLinksShown(on) {
      linksOn = Boolean(on);
      apply(null);
      stage.invalidate();
    },
    select(id) {
      selected = id;
      names.forEach((label, i) => label.classList.toggle("is-selected", list[i].id === id));
      apply(null);
      stage.invalidate();
      for (const fn of selectFns) fn(id);
    },
    onSelect(fn) {
      selectFns.add(fn);
      return () => selectFns.delete(fn);
    },
    /** How many points the six bundles have, and how many were outside the brain before they were moved onto the centre line. */
    fibreCheck() {
      let points = 0;
      let outside = 0;
      const bends = [];
      for (const bundle of bundles) {
        points += bundle.made.strands * bundle.made.per;
        outside += bundle.made.outside + bundle.made.centre_outside;
        bends.push(bundle.made.bend);
      }
      return { points, outside, bends };
    },
    /**
     * For the checks: draw everything (`all`), only the links, only the brain as a solid shape
     * (`brain`), or only the brain as the view draws it (`surface`).
     */
    show(next) {
      what = next;
      const all = what === "all";
      head.mesh.visible = all;
      leads.style.display = all ? "" : "none";
      labels.hidden = !all;
      for (const node of nodes) node.ball.visible = all;
      brain.setLook(what === "brain" ? 1 : BRAIN_OPACITY, what !== "links");
      apply(null);
      stage.invalidate();
    },
    nodePosition: (id) => byId[id].node,
    setStill(next) {
      stage.setStill(next);
      if (next) {
        stopFrames?.();
        stopFrames = null;
        atOnce();
      } else frames();
    },
    dispose() {
      stopFrames?.();
      labels.remove();
      leads.remove();
      stage.dispose();
    },
  };
  // From the front quarter and only a little above, so that the four outer areas are seen
  // apart from each other (from higher up, the upper and lower ones fall in one line).
  stage.place([-0.74, 0.62, 0.24], 540, [0, -24, 14]);
  atOnce();
  return view;
}
