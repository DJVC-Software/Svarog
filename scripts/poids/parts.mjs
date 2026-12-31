// Où le poids d'un catalogue se trouve : les descriptions, les noms
// d'outil, la clé `"$schema"` recopiée par outil.
//
// Deux colonnes, et elles ne se mélangent pas dans une même phrase :
//
// - `brut` compte la valeur seule, sans guillemets ni échappement ;
// - `transport` compte ce que la session paie — nom de clé, deux-points,
//   guillemets, échappements, et la virgule qui sépare le champ du suivant.
//
// La seconde est la seule sous laquelle un « on le retirerait sans perdre
// un nom » a un sens : retirer un champ retire sa clé et sa virgule.

import { octets } from './catalogue.mjs';

/** Toutes les valeurs d'une clé donnée, en profondeur. */
function valeursDe(valeur, cle, sortie = []) {
  if (Array.isArray(valeur)) {
    for (const item of valeur) valeursDe(item, cle, sortie);
  } else if (valeur && typeof valeur === 'object') {
    for (const [k, v] of Object.entries(valeur)) {
      if (k === cle && typeof v === 'string') sortie.push(v);
      valeursDe(v, cle, sortie);
    }
  }
  return sortie;
}

function mesurer(valeurs, cle) {
  const brut = valeurs.reduce((a, v) => a + Buffer.byteLength(v, 'utf8'), 0);
  const prefixe = `"${cle}":`;
  const transport = valeurs.reduce(
    (a, v) => a + Buffer.byteLength(prefixe + JSON.stringify(v) + ',', 'utf8'),
    0,
  );
  return { nombre: valeurs.length, brut, transport };
}

/** Ce que pèsent descriptions, noms et `"$schema"` dans un catalogue. */
export function parts(outils) {
  return {
    total: octets(outils),
    descriptions: mesurer(valeursDe(outils, 'description'), 'description'),
    noms: mesurer(
      outils.map((outil) => outil.name),
      'name',
    ),
    schema: mesurer(valeursDe(outils, '$schema'), '$schema'),
  };
}

/** Médiane et moyenne du poids d'un outil, sur l'assiette donnée. */
export function statistiques(outils) {
  const poids = outils.map((outil) => octets(outil)).sort((a, b) => a - b);
  const milieu = poids.length / 2;
  const mediane =
    poids.length % 2 === 0
      ? (poids[milieu - 1] + poids[milieu]) / 2
      : poids[Math.floor(milieu)];
  const somme = poids.reduce((a, b) => a + b, 0);
  return { nombre: poids.length, mediane, moyenne: somme / poids.length, somme };
}
