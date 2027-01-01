//! Les refus de la stabilisation (SV-522) : un rendu qui attend une
//! analyse, ou qu'aucune analyse ne peut servir sur ce poste.

/// Un export dont un clip stabilisé n'a pas encore son analyse :
/// `details.clip_ids` les nomme ; attendre la fin de l'analyse, que
/// `media_list` dit, ou couper la stabilisation.
pub(crate) const STABILIZATION_PENDING: &str = "stabilization_pending";

/// Un export dont un clip est stabilisé, sur un poste dont le ffmpeg n'a
/// pas libvidstab : aucune analyse ne peut s'y faire. Installer un ffmpeg
/// qui l'a, ou couper la stabilisation.
pub(crate) const STABILIZATION_UNAVAILABLE: &str = "stabilization_unavailable";
