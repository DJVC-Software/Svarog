//! Les teintes des graphiques de Diffusion (SV-425) qui ne sont pas celles
//! d'un réseau : les quatre parts de l'engagement.
//!
//! Ce sont les quatre premières teintes catégorielles d'une palette
//! validée sur fond sombre (bleu, orange, turquoise, jaune) : deux parts
//! voisines restent distinctes pour un œil daltonien, et aucune n'est le
//! vert de l'accent ni l'orange d'un constat.

use egui::Color32;

/// Réactions, commentaires, partages et enregistrements, dans cet ordre.
pub(crate) const ENGAGEMENT: [Color32; 4] = [
    Color32::from_rgb(51, 140, 237),
    Color32::from_rgb(231, 102, 36),
    Color32::from_rgb(0, 168, 136),
    Color32::from_rgb(210, 142, 5),
];
