#!/usr/bin/env node
// Ce que pèse le catalogue d'outils MCP, et ce que la fusion par forme lui
// coûte. Tous les chiffres de l'ADR 0007 § Nommage sortent d'ici :
// `node scripts/poids-outils.mjs` les réimprime.
//
// Convention de comptage, unique : JSON compact, clés d'objet triées,
// octets UTF-8. La **contribution** d'une liste d'outils au catalogue
// compte leurs virgules de séparation, de sorte que « séparés » et
// « fusionné » se comptent de la même façon — sans quoi la colonne d'un
// tableau nu et celle d'un objet nu diffèrent de deux octets par famille.

import { canonique, instantane, octets, verifierTri } from './poids/catalogue.mjs';
import { parts, statistiques } from './poids/parts.mjs';
import { analogues } from './poids/analogues.mjs';
import { eclater, fusionner, garnirDescription, umbrella } from './poids/fusion.mjs';

// `main` tel que l'ADR le chiffre, et non la branche : la fusion de la pile
// de SV-266 y publie le `timeline_edit` de SV-284, et `main` réimprimerait
// alors 25 050 octets là où l'ADR en écrit 24 197.
const MAIN = 'e883c38';
const REFS = [MAIN, 'feat/SV-284-duree-de-fondu', 'feat/SV-147-sous-titres'];
const MESURE = 'feat/SV-147-sous-titres';

/** Les quatre nombres que SV-264 a consignés : la méthode doit les rendre. */
const TEMOINS = [
  { ref: '5658a93~1', catalogue: 21577, timelineEdit: 8908 },
  { ref: '8e70d68', catalogue: 24197, timelineEdit: 11528 },
];

const contribution = (outils) =>
  outils.reduce((a, outil) => a + octets(outil), 0) + outils.length - 1;

const ligne = (...cellules) => console.log(cellules.join(' | '));
const ecart = (delta) => (delta >= 0 ? `+${delta}` : `${delta}`);
const rendu = (a, b) => (a - b >= 0 ? `rend ${a - b}` : `coûte ${b - a}`);

/** Le contrôle sans lequel aucun chiffre de ce fichier ne vaut. */
function validation() {
  console.log('## Validation du modèle');
  for (const ref of REFS) {
    ligne(ref, `tri neutre à ${verifierTri(instantane(ref))} octets`);
  }
  for (const temoin of TEMOINS) {
    const outils = instantane(temoin.ref);
    const te = octets(outils.find((o) => o.name === 'timeline_edit'));
    const catalogue = octets(outils);
    ligne(
      `témoin SV-264 ${temoin.ref}`,
      `catalogue ${catalogue} (consigné ${temoin.catalogue})`,
      `timeline_edit ${te} (consigné ${temoin.timelineEdit})`,
      catalogue === temoin.catalogue && te === temoin.timelineEdit ? 'reproduit' : 'DIVERGENT',
    );
  }
  for (const ref of REFS) {
    const publie = instantane(ref).find((o) => o.name === 'timeline_edit');
    const separes = eclater(publie, (op) => `timeline_${op}`);
    const refusionne = fusionner({
      outils: separes,
      ops: publie.inputSchema.oneOf.map((b) => b.properties.op.const),
      nom: 'timeline_edit',
      umbrella: publie.description,
    });
    ligne(
      `${ref} timeline_edit`,
      `publié ${octets(publie)}`,
      `éclaté en 14 outils puis refusionné ${octets(refusionne)}`,
      `écart ${octets(refusionne) - octets(publie)}`,
      canonique(refusionne) === canonique(publie) ? 'identique clé pour clé' : 'DIVERGENT',
    );
  }
}

function catalogues() {
  console.log('\n## Catalogues publiés');
  for (const ref of REFS) {
    const outils = instantane(ref);
    const te = outils.find((o) => o.name === 'timeline_edit');
    ligne(ref, `${outils.length} noms`, `${octets(outils)} o`, `timeline_edit ${octets(te)} o`);
  }
}

/** Le tronc : l'outil composé sans ses branches ni ses `$defs`. */
function troncs() {
  console.log('\n## Le tronc de timeline_edit, et la prose qui départage ses op');
  for (const ref of REFS) {
    const te = instantane(ref).find((o) => o.name === 'timeline_edit');
    const ops = te.inputSchema.oneOf.length;
    const description = Buffer.byteLength(te.description, 'utf8');
    ligne(
      ref,
      `${ops} op`,
      `outil ${octets(te)} o`,
      `tronc ${octets(umbrella(te))} o`,
      `description ${description} o`,
      `branches ${te.inputSchema.oneOf.reduce((a, b) => a + octets(b), 0)} o`,
      `$defs ${octets(te.inputSchema.$defs ?? {})} o`,
      `densité ${(description / ops).toFixed(1)} o de prose par op`,
    );
  }
}

const FAMILLES = [
  {
    nom: 'project',
    membres: ['project_new', 'project_open', 'project_save', 'project_close'],
    ops: ['new', 'open', 'save', 'close'],
  },
  {
    nom: 'render',
    membres: ['render_start', 'render_status', 'render_cancel'],
    ops: ['start', 'status', 'cancel'],
  },
  {
    nom: 'media',
    membres: ['media_import', 'media_list', 'media_info'],
    ops: ['import', 'list', 'info'],
  },
  { nom: 'subtitles', membres: ['subtitles_set', 'subtitles_get'], ops: ['set', 'get'] },
  {
    nom: 'timeline_history',
    membres: ['timeline_undo', 'timeline_redo'],
    ops: ['undo', 'redo'],
  },
];

function fusionnerFamille(outils, famille) {
  const membres = famille.membres.map((nom) => outils.find((o) => o.name === nom));
  return {
    membres,
    fusionne: fusionner({ outils: membres, ops: famille.ops, nom: famille.nom }),
  };
}

function familles(densite) {
  console.log(`\n## Les familles réelles de ${MESURE}, fusionnées (prose nulle)`);
  const outils = instantane(MESURE);
  let separesTotal = 0;
  let videTotal = 0;
  let garniTotal = 0;
  for (const famille of FAMILLES) {
    const { membres, fusionne } = fusionnerFamille(outils, famille);
    const a = contribution(membres);
    const b = contribution([fusionne]);
    separesTotal += a;
    videTotal += b;
    garniTotal += contribution([garnirDescription(fusionne, densite)]);
    ligne(
      `${famille.nom} { op: ${famille.ops.join(' | ')} }`,
      `${membres.length} → 1`,
      `séparés ${a}`,
      `fusionné ${b}`,
      rendu(a, b),
    );
  }
  agregats(octets(outils), separesTotal, videTotal, garniTotal);
}

/** Le catalogue publié ramené de seize noms à sept, sous les deux formes. */
function agregats(a, separes, vide, garni) {
  console.log(`\n## Le catalogue publié de ${MESURE}, ramené de 16 noms à 7`);
  const b = a - separes + vide;
  const c = a - separes + garni;
  ligne('A — publié tel quel', '16 noms', `${a} o`, '—');
  ligne('B — cinq familles fusionnées, prose nulle', '7 noms', `${b} o`, ecart(b - a));
  ligne(
    'C — idem, prose à la densité mesurée',
    '7 noms',
    `${c} o`,
    `${ecart(c - a)} (${(((c - a) / a) * 100).toFixed(1)} %)`,
  );
}

const SOUS_ENSEMBLES = [
  { nom: 'les 14 variantes', choix: () => true },
  { nom: 'les 7 avec $ref', choix: (o) => canonique(o).includes('$ref') },
  { nom: 'les 7 sans $ref', choix: (o) => !canonique(o).includes('$ref') },
  { nom: 'insert + overwrite', choix: (o) => ['insert', 'overwrite'].includes(o.op) },
  { nom: 'move + slip', choix: (o) => ['move', 'slip'].includes(o.op) },
];

function sousEnsembles(ref) {
  console.log(`\n## Où la fusion paie, sur des sous-ensembles réels de timeline_edit (${ref})`);
  const te = instantane(ref).find((o) => o.name === 'timeline_edit');
  const separes = eclater(te, (op) => `timeline_${op}`).map((outil, i) => ({
    ...outil,
    op: te.inputSchema.oneOf[i].properties.op.const,
  }));
  for (const { nom, choix } of SOUS_ENSEMBLES) {
    const membres = separes.filter(choix);
    const fusionne = fusionner({
      outils: membres,
      ops: membres.map((o) => o.op),
      nom: 'timeline_edit',
    });
    const a = contribution(membres);
    const b = contribution([fusionne]);
    const places = membres.length - 1;
    ligne(
      nom,
      `$defs partagés ${octets(fusionne.inputSchema.$defs ?? {})} o`,
      `séparés ${a}`,
      `fusionné ${b}`,
      `${rendu(a, b)} o pour ${places} place${places > 1 ? 's' : ''}`,
      a > b ? `${((a - b) / places).toFixed(0)} o par place` : '—',
    );
  }
}

function troisFusions(densite) {
  console.log(`\n## Les trois fusions retenues, sur analogues bâtis depuis ${MESURE}`);
  const outils = instantane(MESURE);
  let vide = 0;
  let garni = 0;
  for (const cas of analogues(outils)) {
    const fusionne = fusionner({ outils: cas.outils, ops: cas.ops, nom: cas.nom });
    const a = contribution(cas.outils);
    const b = contribution([fusionne]);
    const c = contribution([garnirDescription(fusionne, densite)]);
    vide += b - a;
    garni += c - a;
    ligne(
      `${cas.nom} ${cas.outils.length} → 1`,
      `sources ${cas.sources.join(' + ')}`,
      `séparés ${a}`,
      `fusionné ${b}`,
      rendu(a, b),
      `prose à la densité : ${ecart(c - a)}`,
    );
  }
  const total = octets(outils);
  ligne(
    'les trois réunies',
    `prose nulle ${ecart(vide)}`,
    `prose à la densité ${ecart(garni)}`,
    `soit ${((garni / total) * 100).toFixed(2)} % de ${total} o publiés`,
  );
}

function partsDuCatalogue() {
  console.log(`\n## Où le poids se trouve vraiment (${MESURE})`);
  const outils = instantane(MESURE);
  const p = parts(outils);
  for (const nom of ['descriptions', 'noms', 'schema']) {
    const part = p[nom];
    ligne(
      nom,
      `${part.nombre} occurrences`,
      `valeurs brutes ${part.brut} o (${((part.brut / p.total) * 100).toFixed(1)} %)`,
      `transport ${part.transport} o (${((part.transport / p.total) * 100).toFixed(1)} %)`,
    );
  }
}

function extrapolation() {
  console.log('\n## Extrapolation du catalogue à trente noms');
  const outils = instantane(MESURE);
  const total = octets(outils);
  for (const [assiette, echantillon] of [
    ['les 16 outils publiés', outils],
    ['hors timeline_edit (15 outils)', outils.filter((o) => o.name !== 'timeline_edit')],
  ]) {
    const s = statistiques(echantillon);
    ligne(
      assiette,
      `médiane ${s.mediane}`,
      `moyenne ${s.moyenne.toFixed(1)}`,
      `${total} + 14 × médiane = ${Math.round(total + 14 * s.mediane)}`,
      `+ 14 × moyenne = ${Math.round(total + 14 * s.moyenne)}`,
    );
  }
}

validation();
catalogues();
troncs();
const modele = instantane(MESURE).find((o) => o.name === 'timeline_edit');
const densite =
  Buffer.byteLength(modele.description, 'utf8') / modele.inputSchema.oneOf.length;
familles(densite);
sousEnsembles(MAIN);
troisFusions(densite);
partsDuCatalogue();
extrapolation();
