//! La liste blanche des formes d'`xfade` qu'une transition d'extension
//! peut nommer (SV-552).
//!
//! **Fermée, et sans `custom`.** `custom` rend une expression libre
//! (`expr`) : un manifeste n'écrit jamais d'expression, seulement le nom
//! d'une forme que ffmpeg dessine lui-même. Aucune option n'accompagne le
//! nom : la durée et l'instant sont ceux que le compilateur calcule pour
//! toutes les transitions.
//!
//! **Ce que tous les ffmpeg admis connaissent.** Les cinquante-huit noms
//! qui suivent sont ceux de `ffmpeg -h filter=xfade`, relevés identiques
//! sur ffmpeg 7.0.2 (le minimum que `svarog_media::ffmpeg_bin` exige,
//! Ubuntu 24.10), 8.0.1 (la CI, Ubuntu 26.04) et 9.0.3 ; dans l'ordre de
//! ffmpeg. Un nom qu'une version plus récente ajouterait attend qu'elle
//! soit le minimum.

/// Les formes admises.
const XFADE: [&str; 58] = [
    "fade",
    "wipeleft",
    "wiperight",
    "wipeup",
    "wipedown",
    "slideleft",
    "slideright",
    "slideup",
    "slidedown",
    "circlecrop",
    "rectcrop",
    "distance",
    "fadeblack",
    "fadewhite",
    "radial",
    "smoothleft",
    "smoothright",
    "smoothup",
    "smoothdown",
    "circleopen",
    "circleclose",
    "vertopen",
    "vertclose",
    "horzopen",
    "horzclose",
    "dissolve",
    "pixelize",
    "diagtl",
    "diagtr",
    "diagbl",
    "diagbr",
    "hlslice",
    "hrslice",
    "vuslice",
    "vdslice",
    "hblur",
    "fadegrays",
    "wipetl",
    "wipetr",
    "wipebl",
    "wipebr",
    "squeezeh",
    "squeezev",
    "zoomin",
    "fadefast",
    "fadeslow",
    "hlwind",
    "hrwind",
    "vuwind",
    "vdwind",
    "coverleft",
    "coverright",
    "coverup",
    "coverdown",
    "revealleft",
    "revealright",
    "revealup",
    "revealdown",
];

/// Le nom admis égal à `name`, prêté pour toute la durée du programme ;
/// `None` hors de la liste.
pub(super) fn admitted(name: &str) -> Option<&'static str> {
    XFADE.iter().copied().find(|known| *known == name)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn the_list_holds_each_name_once_and_no_custom_expression() {
        let names: BTreeSet<_> = XFADE.iter().collect();
        assert_eq!(names.len(), XFADE.len());
        assert_eq!(admitted("custom"), None);
        assert_eq!(admitted("diagtl"), Some("diagtl"));
        assert_eq!(admitted("DiagTL"), None);
        assert_eq!(admitted("fade:expr=1"), None);
    }
}
