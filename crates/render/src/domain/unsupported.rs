//! Ce que le compilateur (`compile.rs`) ne traduit pas encore en graphe
//! de filtres. Une liste provisoire : SV-072 compile une piste vidéo de
//! clips bout à bout, SV-073 la vitesse à laquelle ils jouent, SV-074
//! leur son et le mélange des pistes, SV-076 les calques texte, et
//! chaque ticket qui suit en retire une entrée plutôt que d'en ajouter
//! une variante d'erreur. Quand la liste sera vide, le type partira
//! avec elle.
//!
//! Une entrée peut aussi se **resserrer** au lieu de partir : SV-075 a
//! remplacé « une transition » par « une transition coupée par la borne
//! de l'intervalle », les fondus étant désormais montés. La valeur
//! `"transitions"` que l'agent lisait dans `details.what` n'existe plus
//! (ADR 0007 § Versionnage). SV-401 a retiré « plusieurs pistes
//! vidéo », désormais composées l'une sur l'autre : la valeur
//! `"multiple_video_tracks"` n'existe plus.

use std::fmt::{self, Display, Formatter};

/// Trait de la timeline que le compilateur refuse encore
/// ([`Error::Unsupported`](crate::Error::Unsupported)).
///
/// Chaque variante nomme le ticket qui la lève ; un rendu qui en
/// rencontre une est refusé avant tout lancement, jamais rendu à moitié.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsupported {
    /// Une transition que la borne de l'intervalle demandé **coupe** :
    /// son emprise ([`Transition::footprint`](svarog_timeline::Transition::footprint))
    /// déborde de ce qu'on rend. Un `xfade` commence toujours au début de
    /// son mélange ; démarrer en plein fondu demanderait de monter le
    /// fondu entier puis de tailler le composite, donc d'écrire un
    /// instant absolu dans une branche (`compile/transitions.rs`).
    ///
    /// Un fondu **contenu** dans l'intervalle se rend depuis SV-075, et
    /// un fondu qui n'y touche pas ne le concerne pas : seul celui que la
    /// borne traverse tombe ici.
    TransitionAcrossWindow,
    /// Une piste de sous-titres. Aucun ticket du jalon ne la lève : elle
    /// ne porte rien que le compilateur puisse lire, et les sous-titres
    /// d'un rendu arrivent par sa sortie ([`Subtitles`](crate::Subtitles),
    /// SV-077), pas par la timeline. Elle se traduira le jour où le
    /// domaine lui donnera un contenu.
    Subtitles,
}

impl Display for Unsupported {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TransitionAcrossWindow => "une transition coupée par la borne de l'intervalle",
            Self::Subtitles => "des sous-titres",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_refusal_names_what_is_missing_in_french() {
        let named = [
            (
                Unsupported::TransitionAcrossWindow,
                "une transition coupée par la borne de l'intervalle",
            ),
            (Unsupported::Subtitles, "des sous-titres"),
        ];
        for (what, text) in named {
            assert_eq!(what.to_string(), text);
        }
    }
}
