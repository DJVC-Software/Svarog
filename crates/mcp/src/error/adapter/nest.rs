//! Les refus d'un bloc imbriqué (SV-525) : un rendu qui attend le
//! pré-rendu d'un bloc, et un bloc qu'un lot voudrait faire.

/// Un rendu dont un clip cite un bloc imbriqué sans pré-rendu fini :
/// `details.media_ids` les nomme ; attendre la fin du pré-rendu, que
/// `media_list` dit (`nested.state`).
pub(crate) const NEST_PENDING: &str = "nest_pending";

/// `nest` ou `unnest` dans un lot : imbriquer pose le contenu dans la
/// médiathèque, à côté de la timeline, ce qu'un lot ne sait pas défaire
/// en bloc. L'un et l'autre se jouent seuls.
pub(crate) const NEST_IN_BATCH: &str = "nest_in_batch";
