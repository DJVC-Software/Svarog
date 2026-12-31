// Les trois fusions retenues par l'ADR 0007 § Nommage ne sont pas livrées :
// `media_analyze`, `preview` et `otio` n'existent dans aucun `tools/list`.
// Ce qu'on peut en mesurer est un **analogue**, et la règle de construction
// est la seule chose qui rende le chiffre reproductible :
//
//   chaque op d'un analogue est le schéma ET la description d'un outil (ou
//   d'une op) réellement publié sur la référence mesurée, copiés verbatim ;
//   seul le nom change.
//
// Les sources sont choisies sur la **forme des paramètres** que les étapes
// du backlog donnent à chaque op, et elles sont nommées ci-dessous. Un
// chiffre d'analogue dépend de ce choix : ce qui est robuste est le signe
// et l'ordre de grandeur, pas l'unité.

import { eclater } from './fusion.mjs';

/**
 * Les trois analogues, bâtis sur le catalogue passé.
 *
 * - `otio` : ses deux op prennent un `path` et rien d'autre (SV-153).
 *   Sources : `media_import` et `project_open`, les deux seuls outils
 *   publiés dont le schéma est un `path` seul.
 * - `preview` : ses deux op ont des paramètres **disjoints** — un instant
 *   d'un côté, un intervalle de l'autre (SV-149, SV-150). Sources : les op
 *   `split` (`at`, `track_id`) et `extract` (`range`) de `timeline_edit`.
 * - `media_analyze` : ses trois op ne partagent qu'un identifiant, le reste
 *   disjoint (SV-151). Sources : les op `lift` (`range`, `track_id`),
 *   `remove_track` (`track_id`) et `split` (`at`, `track_id`) de
 *   `timeline_edit` — elles ne partagent que `track_id`.
 */
export function analogues(outils) {
  const nomme = (nom) => outils.find((outil) => outil.name === nom);
  const composé = nomme('timeline_edit');
  const ops = Object.fromEntries(
    eclater(composé, (op) => op).map((outil) => [outil.name, outil]),
  );
  return [
    {
      nom: 'otio',
      ops: ['export', 'import'],
      separes: ['otio_export', 'otio_import'],
      sources: ['media_import', 'project_open'],
      outils: [nomme('media_import'), nomme('project_open')],
    },
    {
      nom: 'preview',
      ops: ['frame', 'sheet'],
      separes: ['preview_frame', 'preview_sheet'],
      sources: ['timeline_edit/split', 'timeline_edit/extract'],
      outils: [ops.split, ops.extract],
    },
    {
      nom: 'media_analyze',
      ops: ['waveform', 'silences', 'scenes'],
      separes: ['media_waveform', 'media_silences', 'media_scenes'],
      sources: [
        'timeline_edit/lift',
        'timeline_edit/remove_track',
        'timeline_edit/split',
      ],
      outils: [ops.lift, ops.remove_track, ops.split],
    },
  ];
}
