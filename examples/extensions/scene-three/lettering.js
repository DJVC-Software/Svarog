// Un texte en relief sans fichier de police : la police du système dessine
// le texte sur un canevas, ses contours en sont tirés (carrés marchants),
// et three.js les extrude. Aucun caractère n'est exclu : ce que la police
// du poste sait écrire, le relief le suit.
import * as THREE from "three";

// La hauteur de dessin du texte, en pixels, et le pas d'échantillonnage :
// assez fin pour des courbes lisses, assez gros pour peu de sommets.
const SIZE = 160;
const STEP = 2;

// Le texte dessiné en blanc sur fond vide, et sa couverture par point.
function coverage(text, family) {
  const canvas = document.createElement("canvas");
  const pen = canvas.getContext("2d", { willReadFrequently: true });
  const font = `bold ${SIZE}px ${family}`;
  pen.font = font;
  const width = Math.ceil(pen.measureText(text).width) + 4 * STEP;
  const height = Math.ceil(SIZE * 1.3) + 4 * STEP;
  canvas.width = width;
  canvas.height = height;
  pen.font = font;
  pen.fillStyle = "#fff";
  pen.textBaseline = "middle";
  pen.fillText(text, 2 * STEP, height / 2);
  const pixels = pen.getImageData(0, 0, width, height).data;
  const columns = Math.floor(width / STEP) + 1;
  const rows = Math.floor(height / STEP) + 1;
  const at = (i, j) => {
    const x = i * STEP, y = j * STEP;
    if (x >= width || y >= height) return 0;
    return pixels[(y * width + x) * 4 + 3] / 255;
  };
  return { at, columns, rows };
}

// Les segments de contour, orientés : chaque cellule relie l'arête où le
// tour de la cellule sort du texte à celle où il y rentre, si bien que
// deux cellules voisines s'enchaînent toujours dans le même sens.
function segments({ at, columns, rows }) {
  const points = new Map();
  const point = (key, a, b, va, vb) => {
    if (!points.has(key)) {
      const k = (0.5 - va) / (vb - va);
      points.set(key, [a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])]);
    }
    return key;
  };
  const next = new Map();
  for (let j = 0; j < rows - 1; j++) {
    for (let i = 0; i < columns - 1; i++) {
      const corners = [[i, j], [i + 1, j], [i + 1, j + 1], [i, j + 1]];
      const values = corners.map(([x, y]) => at(x, y));
      const edges = [`h${i},${j}`, `v${i + 1},${j}`, `h${i},${j + 1}`, `v${i},${j}`];
      const crossings = [];
      for (let e = 0; e < 4; e++) {
        const inA = values[e] >= 0.5, inB = values[(e + 1) % 4] >= 0.5;
        if (inA === inB) continue;
        point(edges[e], corners[e], corners[(e + 1) % 4], values[e], values[(e + 1) % 4]);
        crossings.push({ edge: edges[e], leaving: inA });
      }
      pair(crossings, values.reduce((a, b) => a + b) / 4 >= 0.5, next);
    }
  }
  return { points, next };
}

// Chaque sortie rejoint l'entrée suivante sur le tour de la cellule si le
// centre est dans le texte, la précédente sinon : un col se tranche selon
// son centre, jamais au hasard.
function pair(crossings, centreInside, next) {
  const n = crossings.length;
  for (let c = 0; c < n; c++) {
    if (!crossings[c].leaving) continue;
    const other = crossings[(c + (centreInside || n === 2 ? 1 : n - 1)) % n];
    next.set(crossings[c].edge, other.edge);
  }
}

// Les contours fermés, en coordonnées du monde (y vers le haut).
function loops({ points, next }, scale) {
  const seen = new Set();
  const found = [];
  for (const start of next.keys()) {
    if (seen.has(start)) continue;
    const loop = [];
    for (let edge = start; edge !== undefined && !seen.has(edge); edge = next.get(edge)) {
      seen.add(edge);
      const [x, y] = points.get(edge);
      loop.push(new THREE.Vector2(x * STEP * scale, -y * STEP * scale));
    }
    if (loop.length >= 3) found.push(smoothed(loop));
  }
  return found;
}

// Le contour adouci, puis allégé : l'escalier des pixels lissé, qui sinon
// ride les flancs du relief sous la lumière, et les points sans virage ôtés.
function smoothed(loop) {
  let points = loop;
  for (let pass = 0; pass < 3; pass++) {
    points = points.map((p, i) => {
      const a = points[(i + points.length - 1) % points.length];
      const b = points[(i + 1) % points.length];
      return new THREE.Vector2((a.x + 2 * p.x + b.x) / 4, (a.y + 2 * p.y + b.y) / 4);
    });
  }
  const kept = points.filter((p, i) => {
    const a = points[(i + points.length - 1) % points.length];
    const b = points[(i + 1) % points.length];
    const turn = Math.abs((p.x - a.x) * (b.y - p.y) - (p.y - a.y) * (b.x - p.x));
    return turn > 1e-3 * p.distanceToSquared(a) + 1e-12;
  });
  return kept.length >= 3 ? kept : points;
}

function inside(point, polygon) {
  let hit = false;
  for (let a = 0, b = polygon.length - 1; a < polygon.length; b = a++) {
    const [p, q] = [polygon[a], polygon[b]];
    if ((p.y > point.y) !== (q.y > point.y) && point.x < ((q.x - p.x) * (point.y - p.y)) / (q.y - p.y) + p.x) hit = !hit;
  }
  return hit;
}

// Les formes : chaque contour extérieur, avec les trous qu'il contient.
// Le plus grand contour est forcément extérieur ; son sens donne celui de
// tous les autres extérieurs.
function shapes(found) {
  const area = (loop) => THREE.ShapeUtils.area(loop);
  const largest = found.reduce((a, b) => (Math.abs(area(b)) > Math.abs(area(a)) ? b : a), found[0]);
  const outerSign = Math.sign(area(largest));
  const outers = found.filter((loop) => Math.sign(area(loop)) === outerSign);
  const holes = found.filter((loop) => Math.sign(area(loop)) !== outerSign);
  const made = outers.map((loop) => ({ loop, shape: new THREE.Shape(loop) }));
  for (const hole of holes) {
    const owners = made.filter(({ loop }) => inside(hole[0], loop));
    owners.sort((a, b) => Math.abs(area(a.loop)) - Math.abs(area(b.loop)));
    if (owners.length) owners[0].shape.holes.push(new THREE.Path(hole));
  }
  return made.map(({ shape }) => shape);
}

// Le texte en relief, centré, `height` unités de haut pour une capitale.
export function lettering(text, { height, depth, family = "sans-serif" }) {
  if (!text.trim()) return new THREE.BufferGeometry();
  const scale = height / (SIZE * 0.72);
  const found = loops(segments(coverage(text, family)), scale);
  if (!found.length) return new THREE.BufferGeometry();
  const bevel = depth * 0.18;
  const geometry = new THREE.ExtrudeGeometry(shapes(found), {
    depth,
    curveSegments: 1,
    bevelEnabled: true,
    bevelThickness: bevel,
    bevelSize: Math.min(bevel, height * 0.03),
    bevelSegments: 3,
  });
  geometry.computeBoundingBox();
  geometry.center();
  return geometry;
}
