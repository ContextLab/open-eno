// The meshes of the 3D views: read from assets/meshes.json, which ships with the app.
// Vertices are 16-bit whole numbers in base64, divided by `scale` to give millimetres; faces
// are 16-bit (or, when `wide`, 32-bit) indices.
import * as THREE from "../../vendor/three/build/three.module.js";

let loading = null;

/** The app's own JSON files, fetched from inside the app. */
export async function loadJson(name) {
  const response = await fetch(new URL(`../../assets/${name}`, import.meta.url));
  if (!response.ok) throw new Error(`${name} could not be read (${response.status})`);
  return response.json();
}

export function bytesOf(base64) {
  const text = atob(base64);
  const bytes = new Uint8Array(text.length);
  for (let i = 0; i < text.length; i += 1) bytes[i] = text.charCodeAt(i);
  return bytes;
}

function decode(mesh, scale) {
  const whole = new Int16Array(bytesOf(mesh.v).buffer);
  const positions = new Float32Array(whole.length);
  for (let i = 0; i < whole.length; i += 1) positions[i] = whole[i] / scale;
  const raw = bytesOf(mesh.f).buffer;
  const index = mesh.wide ? new Uint32Array(raw) : new Uint16Array(raw);
  return { positions, index };
}

/** A geometry with normals from decoded positions and faces. */
export function geometryOf({ positions, index }) {
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  geometry.setIndex(new THREE.BufferAttribute(index, 1));
  geometry.computeVertexNormals();
  return geometry;
}

/** The head and the brain, decoded once: `{ head, brain }`, each `{ positions, index }`. */
export function loadMeshes() {
  if (!loading) {
    loading = loadJson("meshes.json").then((file) => ({
      head: decode(file.head, file.scale),
      brain: decode(file.brain, file.scale),
    }));
    loading.catch(() => (loading = null));
  }
  return loading;
}
