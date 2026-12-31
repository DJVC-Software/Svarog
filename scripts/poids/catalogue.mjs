// Lecture des instantanés `tools/list` et comptage d'octets.
//
// Une seule convention de comptage, et elle vaut pour tout ce que ce
// répertoire publie : **JSON compact, clés d'objet triées, octets UTF-8**.
// Le tri rend la mesure indépendante de l'ordre d'insertion des objets que
// le modèle de fusion construit ; sur les instantanés du dépôt, qui sont
// déjà triés, il ne change pas un octet (contrôlé par `verifierTri`).

import { execFileSync } from 'node:child_process';

const CHEMIN =
  'crates/mcp/src/server/snapshots/svarog_mcp__server__tests__tools_list.snap';

/** Trie récursivement les clés d'objet ; les tableaux gardent leur ordre. */
function trier(valeur) {
  if (Array.isArray(valeur)) return valeur.map(trier);
  if (valeur && typeof valeur === 'object') {
    const tri = {};
    for (const cle of Object.keys(valeur).sort()) tri[cle] = trier(valeur[cle]);
    return tri;
  }
  return valeur;
}

/** La forme compacte et triée d'une valeur JSON, telle qu'on la compte. */
export function canonique(valeur) {
  return JSON.stringify(trier(valeur));
}

/** Octets UTF-8 de la forme canonique d'une valeur JSON. */
export function octets(valeur) {
  return Buffer.byteLength(canonique(valeur), 'utf8');
}

/**
 * Le catalogue publié par une référence git, lu sur son instantané.
 * L'en-tête YAML d'`insta` est retiré avant l'analyse.
 */
export function instantane(ref) {
  const brut = execFileSync('git', ['show', `${ref}:${CHEMIN}`], {
    encoding: 'utf8',
    maxBuffer: 1 << 26,
  });
  const fin = brut.indexOf('---', 3);
  if (fin < 0) throw new Error(`en-tête d'instantané introuvable sur ${ref}`);
  return JSON.parse(brut.slice(brut.indexOf('\n', fin) + 1));
}

/**
 * Contrôle que la convention de tri ne déplace aucun octet du publié : si
 * elle en déplaçait, tous les écarts mesurés ici porteraient ce biais.
 */
export function verifierTri(outils) {
  const brut = Buffer.byteLength(JSON.stringify(outils), 'utf8');
  const trie = octets(outils);
  if (brut !== trie) {
    throw new Error(`l'instantané n'est pas trié : ${brut} contre ${trie}`);
  }
  return trie;
}
