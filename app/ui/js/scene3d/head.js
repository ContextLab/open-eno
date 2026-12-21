// The head: a see-through shell, bright where it is seen edge-on and clear in the middle, so
// that what is inside it stays in view.
import * as THREE from "../../vendor/three/build/three.module.js";
import { geometryOf } from "./meshes.js";

const VERTEX = `
  varying vec3 vNormal;
  varying vec3 vToEye;
  varying float vHeight;
  void main() {
    vec4 inView = modelViewMatrix * vec4(position, 1.0);
    vNormal = normalize(normalMatrix * normal);
    vToEye = normalize(-inView.xyz);
    vHeight = position.z;
    gl_Position = projectionMatrix * inView;
  }
`;

const FRAGMENT = `
  uniform float uStrength;
  varying vec3 vNormal;
  varying vec3 vToEye;
  varying float vHeight;
  void main() {
    float facing = abs(dot(normalize(vNormal), normalize(vToEye)));
    float rim = pow(1.0 - facing, 2.2);
    float lit = max(dot(normalize(vNormal), normalize(vec3(-0.4, 0.5, 0.75))), 0.0);
    vec3 colour = mix(vec3(0.29, 0.38, 0.66), vec3(0.72, 0.80, 1.0), 0.25 + 0.6 * lit) + vec3(0.45, 0.58, 0.95) * rim * 0.7;
    // The neck fades out below the chin.
    float neck = smoothstep(-210.0, -120.0, vHeight);
    float alpha = (0.10 + 0.12 * lit + 0.58 * rim) * uStrength * neck;
    gl_FragColor = vec4(colour, alpha);
  }
`;

/** Add the head to the stage. `strength` 1 is the fit view's head; less fades it back. */
export function createHead(stage, meshes, { strength = 1 } = {}) {
  const material = new THREE.ShaderMaterial({
    uniforms: { uStrength: { value: strength } },
    vertexShader: VERTEX,
    fragmentShader: FRAGMENT,
    transparent: true,
    depthWrite: false,
    side: THREE.FrontSide,
  });
  const mesh = new THREE.Mesh(geometryOf(meshes.head), material);
  mesh.renderOrder = 6;
  stage.scene.add(mesh);
  return {
    mesh,
    setStrength(value) {
      material.uniforms.uStrength.value = value;
      stage.invalidate();
    },
  };
}
