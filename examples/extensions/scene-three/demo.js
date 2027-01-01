// La démonstration : un objet qui tourne à la vitesse réglée, un texte en
// relief qui se balance devant lui. Tout dépend de `t`, jamais de l'horloge :
// la même image sort pour le même instant, quel que soit le temps de rendu.
import * as THREE from "three";
import { lettering } from "./lettering.js";

const { values, width, height, transparent } = window.svarog;

// `#rrggbbaa`, l'écriture que Svarog donne à une couleur.
const color = (hex) => new THREE.Color(hex.slice(0, 7));
const alpha = (hex) => parseInt(hex.slice(7, 9) || "ff", 16) / 255;

const SHAPES = {
  "nœud": () => new THREE.TorusKnotGeometry(0.62, 0.2, 256, 32),
  cube: () => new THREE.BoxGeometry(1.15, 1.15, 1.15, 1, 1, 1),
  "sphère": () => new THREE.IcosahedronGeometry(0.85, 6),
  tore: () => new THREE.TorusGeometry(0.66, 0.26, 48, 160),
  gemme: () => new THREE.IcosahedronGeometry(0.9, 0),
};

const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
renderer.setPixelRatio(1);
renderer.setSize(width, height);
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.setClearColor(color(values.background), transparent ? 0 : alpha(values.background));
document.body.appendChild(renderer.domElement);

const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(32, width / height, 0.1, 100);
camera.position.set(0, 0.25, 6.4);
camera.lookAt(0, -0.1, 0);

scene.add(new THREE.HemisphereLight(0xdfe8ff, 0x302418, 1.1));
const key = new THREE.DirectionalLight(0xffffff, 2.6);
key.position.set(3, 4, 5);
scene.add(key);
const rim = new THREE.DirectionalLight(0x9fc4ff, 1.8);
rim.position.set(-4, 2, -3);
scene.add(rim);

const shaped = SHAPES[values.shape] ?? SHAPES["nœud"];
const object = new THREE.Mesh(
  shaped(),
  new THREE.MeshStandardMaterial({ color: color(values.shape_color), metalness: 0.35, roughness: 0.3, flatShading: values.shape === "gemme" }),
);
object.position.y = 0.42;
scene.add(object);

const title = new THREE.Mesh(
  lettering(values.text, { height: 0.42, depth: 0.14 }),
  new THREE.MeshStandardMaterial({ color: color(values.text_color), metalness: 0.15, roughness: 0.45 }),
);
title.position.set(0, -1.02, 0.6);
const span = (title.geometry.boundingBox?.max.x ?? 0) * 2;
title.scale.setScalar(span > 3.6 ? 3.6 / span : 1);
scene.add(title);

const turn = THREE.MathUtils.degToRad(values.rotation);
window.svarogFrame = (t) => {
  object.rotation.set(0.4 + turn * t * 0.37, turn * t, 0);
  title.rotation.y = 0.22 * Math.sin(t * 1.4);
  title.rotation.x = -0.08 + 0.05 * Math.sin(t * 0.9);
  renderer.render(scene, camera);
};
