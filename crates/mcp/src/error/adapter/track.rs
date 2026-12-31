//! Les refus du fichier de suivi d'un sujet (SV-486), que
//! `timeline_inspect {avoid: [{track_file}]}` lit.

/// Un fichier de suivi qui ne se lit pas, n'est pas du JSON, ou n'a pas la
/// forme documentée (`docs/mcp/montage.md`) : un champ inconnu ou absent,
/// un `fps` nul, une image donnée deux fois. `details.frame` nomme l'image
/// fautive quand il y en a une.
pub(crate) const INVALID_TRACK_FILE: &str = "invalid_track_file";

/// Une boîte d'un fichier de suivi hors de l'image : une valeur négative,
/// non finie, ou un bord au-delà de 100 %. `details.frame` et
/// `details.box` la nomment.
///
/// Ce n'est pas `invalid_track_file` : le fichier a la bonne forme, et
/// c'est le suivi lui-même qu'il faut refaire.
pub(crate) const TRACK_OUT_OF_BOUNDS: &str = "track_out_of_bounds";

/// `transform.follow` (SV-487) sur un clip dont aucune image ne montre le
/// sujet : le fichier n'a aucune boîte, ou aucune à cet `id`, sur ce que
/// le clip joue de sa source. `details.id` nomme le sujet cherché.
///
/// Ce n'est pas `invalid_track_file` : le fichier est juste, c'est le
/// clip, le média ou l'`id` qu'il faut revoir.
pub(crate) const NO_TRACKED_SUBJECT: &str = "no_tracked_subject";
