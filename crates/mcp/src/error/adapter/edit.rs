//! Les codes de refus que `timeline_edit` pose de son propre chef : la garde
//! d'une lecture périmée (SV-273), ceux d'un lot (SV-403) et ceux d'une
//! désignation manquante (SV-430). Séparés d'`adapter.rs`, qui atteignait
//! sa borne de taille ; [`CODES`](super::CODES) les porte comme les autres.

/// Un `trim`, un `slip` ou un `slide` dont le `seen` ne décrit plus le
/// clip ou son groupe de liens : une écriture les a changés depuis la
/// lecture d'où le client a calculé son écart (SV-273).
///
/// Ce n'est pas `unknown_clip` : le clip existe, et `details.found` le
/// porte tel qu'il est, `details.links` les autres membres de son groupe,
/// de quoi recalculer l'écart ; un clip retiré reste le refus du domaine.
/// Ce n'est pas `invalid_cursor` non plus, qui périme
/// une lecture en plusieurs pages et se corrige en relisant : ici, la
/// correction est un autre écart.
pub(crate) const STALE_CLIP: &str = "stale_clip";

/// L'opération de rang `details.index` d'un lot de `timeline_edit` est
/// refusée (SV-403) : rien du lot n'est écrit.
///
/// Un seul code pour tous les refus d'une opération d'un lot — forme mal
/// écrite, garde `seen` périmée, refus du domaine —, comme `link_failed`
/// pour un membre lié : ce qui dit quoi corriger est le refus enveloppé,
/// en `details.source` sous la forme à trois champs ; `details.op` dit
/// l'opération, telle que l'appel l'a écrite, et `details.index` son rang,
/// compté depuis zéro.
pub(crate) const BATCH_FAILED: &str = "batch_failed";

/// Un lot de plus d'opérations que le plafond, que `details.max` porte.
///
/// Ce n'est pas `invalid_limit`, que l'ADR 0007 range sous la pagination :
/// rien ne se pagine ici, la correction est de découper le lot en
/// plusieurs appels.
pub(crate) const BATCH_TOO_LARGE: &str = "batch_too_large";

/// Une opération d'un lot qui est elle-même un lot : un lot est déjà tout
/// ou rien, en un pas, et l'imbriquer ne dirait rien de plus. Rendu en
/// `source` de `batch_failed`.
pub(crate) const NESTED_BATCH: &str = "nested_batch";

/// Une opération qui désigne une piste sans `track_id` ni `track` (SV-430).
///
/// Ce n'est pas `invalid_params` : le schéma ne sait pas exiger l'un *ou*
/// l'autre de deux champs facultatifs, et c'est l'outil qui refuse, par
/// son propre code. Ce n'est pas `exclusive_params`, qui dit l'inverse.
/// `details.parameter` nomme le champ d'identifiant.
pub(crate) const MISSING_TRACK: &str = "missing_track";

/// Un `source` sans `media_id` ni `path` (SV-430), pour la même raison que
/// `missing_track`.
pub(crate) const MISSING_MEDIA: &str = "missing_media";

/// Un `add_sfx` dont le nom, ou le rang de variante, n'est pas dans la
/// bibliothèque de bruitages (SV-476) ; `details.available` porte les noms
/// connus, ou `details.variants` le nombre de variantes du nom.
///
/// Ce n'est pas `missing_media` : l'agent n'a nommé aucun média, il en a
/// nommé un que la bibliothèque n'a pas, et la correction est un autre nom.
pub(crate) const UNKNOWN_SFX: &str = "unknown_sfx";

/// Un `add_sfx` sur un serveur qui n'a pas de bibliothèque de bruitages, ou
/// qui ne sait pas la ranger à côté du projet (SV-476).
pub(crate) const SFX_UNAVAILABLE: &str = "sfx_unavailable";

/// Un `media_import` dont `default_transition.shape` n'est pas une forme
/// de `set_transition` (SV-490) ; `details.available` porte les formes
/// connues.
///
/// Ce n'est pas `invalid_params` : le champ est bien une chaîne, et la
/// correction est une autre forme, que la liste donne.
pub(crate) const UNKNOWN_TRANSITION_SHAPE: &str = "unknown_transition_shape";
