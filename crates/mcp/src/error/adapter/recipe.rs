//! Les refus des médias générés (SV-512) : une recette posée ou réglée
//! par `media_import {recipe}`, et un rendu qui en attend une.

/// Le générateur qu'une recette nomme n'est pas offert : extension
/// absente, inactive dans la fenêtre, refusée, ou sans ce générateur ;
/// `details.extension` la nomme, le message dit lequel.
pub(crate) const GENERATOR_UNAVAILABLE: &str = "generator_unavailable";

/// Un rendu dont la timeline cite des médias générés jamais générés :
/// `details.media_ids` les nomme, à générer avant d'exporter.
pub(crate) const NOT_GENERATED: &str = "not_generated";
