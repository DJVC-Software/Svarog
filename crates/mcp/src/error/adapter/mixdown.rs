//! Les refus de `render_start {mute, variants, stems, cover}` (SV-484,
//! SV-488) : ce qu'un rendu tait et les fichiers qu'il écrit en plus.

/// Une piste nommée par `mute`, par son nom ou son identifiant, qu'aucune
/// piste de son du projet ne porte, ou un nom que plusieurs portent ;
/// `details.tracks` liste celles qu'on peut taire.
///
/// Ce n'est pas `unknown_track`, celui de la timeline : il ne dit qu'un
/// identifiant inconnu, et n'a pas la liste dont l'agent a besoin pour
/// corriger un nom.
pub(crate) const UNKNOWN_MUTE_TRACK: &str = "unknown_mute_track";

/// Un nom de variante vide, hors de `a-z`, `0-9`, `_` et `-`, trop long,
/// ou donné deux fois ; ou plus de variantes que l'outil n'en rend en un
/// appel. `details.name` le nomme.
pub(crate) const INVALID_VARIANT: &str = "invalid_variant";

/// Un modèle de titre de `cover.preset` que l'outil ne connaît pas ;
/// `details.presets` liste ceux qu'il connaît.
///
/// Un nom de chaîne et non une énumération du schéma : un nom mal tapé y
/// tomberait en `invalid_params`, sans la liste qui le corrige.
pub(crate) const UNKNOWN_TITLE_PRESET: &str = "unknown_title_preset";
