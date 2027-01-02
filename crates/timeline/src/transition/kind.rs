//! Les formes d'une transition (SV-444) : les trois fondus d'origine, et
//! la bibliothèque des logiciels de montage — volets, glissements,
//! poussées, zoom, cercles, dissolution, flou, pixels, rideaux.
//!
//! **Le sens se dit par le bord d'où le plan entrant arrive** : un
//! `WipeFromLeft` gagne l'image depuis la gauche, et à mi-durée la moitié
//! gauche montre déjà l'entrant. C'est ce que l'utilisateur voit, et non
//! le sens dans lequel un filtre fait courir sa frontière : le rendu
//! traduit (`render/compile/fade/xfade.rs`).
//!
//! **Les noms sérialisés sont les noms Rust, et ceux d'origine ne
//! changent pas** : un projet écrit avant SV-444 se relit à l'identique.
//!
//! **Une transition d'extension est une référence** (SV-552) : le nom de
//! son extension et son identifiant dans le manifeste, comme un effet
//! d'extension (`clip/extension_effects.rs`). Le domaine ne connaît ni le
//! paquet ni la forme qu'il rend ; elle s'écrit
//! `{"extension": "…", "transition": "…"}` là où une forme du cœur
//! s'écrit `"CrossFade"`.

use serde::{Deserialize, Serialize};

use crate::clip::EffectToken;

/// Forme d'une transition.
///
/// Chacune est une forme que `xfade` rend directement ; l'audio fait un
/// `acrossfade` dans tous les cas. Une transition d'extension n'est pas
/// `Copy` : elle porte deux mots.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum TransitionKind {
    /// Fondu enchaîné : le sortant s'efface pendant que l'entrant apparaît.
    CrossFade,
    /// Fondu au noir, puis depuis le noir.
    DipToBlack,
    /// Fondu au blanc, puis depuis le blanc.
    DipToWhite,
    /// Volet : une frontière nette découvre l'entrant depuis la gauche.
    WipeFromLeft,
    /// Volet depuis la droite.
    WipeFromRight,
    /// Volet depuis le haut.
    WipeFromTop,
    /// Volet depuis le bas.
    WipeFromBottom,
    /// Glissement : l'entrant entre par la gauche et recouvre le sortant,
    /// qui reste en place.
    SlideFromLeft,
    /// Glissement depuis la droite.
    SlideFromRight,
    /// Glissement depuis le haut.
    SlideFromTop,
    /// Glissement depuis le bas.
    SlideFromBottom,
    /// Poussée : l'entrant entre par la gauche et pousse le sortant hors
    /// de l'image.
    PushFromLeft,
    /// Poussée depuis la droite.
    PushFromRight,
    /// Poussée depuis le haut.
    PushFromTop,
    /// Poussée depuis le bas.
    PushFromBottom,
    /// Zoom : le sortant grossit vers le centre et se fond dans l'entrant.
    ZoomIn,
    /// Cercle qui s'ouvre : l'entrant apparaît dans un disque qui grandit
    /// depuis le centre.
    CircleOpen,
    /// Cercle qui se ferme : le sortant reste dans un disque qui se
    /// resserre vers le centre.
    CircleClose,
    /// Dissolution : l'entrant gagne point par point, au hasard.
    Dissolve,
    /// Flou : le sortant se brouille dans l'entrant.
    Blur,
    /// Pixels : l'image se pixellise puis se reforme sur l'entrant.
    Pixelize,
    /// Rideau horizontal : une bande horizontale s'ouvre depuis le milieu.
    CurtainHorizontal,
    /// Rideau vertical : une bande verticale s'ouvre depuis le milieu.
    CurtainVertical,
    /// Une transition qu'une extension apporte (SV-552).
    #[serde(untagged)]
    Extension(ExtensionTransition),
}

/// Une transition d'extension : l'extension qui l'apporte et son
/// identifiant dans ce manifeste.
///
/// ```
/// use svarog_timeline::{Transition, TransitionKind};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let read: Transition = serde_json::from_str(
///     r#"{"kind": {"extension": "transitions-plus", "transition": "vent-droite"},
///         "duration": "1/2"}"#,
/// )?;
/// assert!(matches!(read.kind, TransitionKind::Extension(_)));
/// // Un mot qui pourrait couper le graphe de filtres ne se lit pas.
/// assert!(serde_json::from_str::<Transition>(
///     r#"{"kind": {"extension": "x", "transition": "a;b"}, "duration": "1/2"}"#,
/// )
/// .is_err());
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ExtensionTransition {
    /// Le nom de l'extension qui l'apporte, celui de son manifeste.
    pub extension: EffectToken,
    /// L'identifiant de la transition dans ce manifeste.
    pub transition: EffectToken,
}

impl TransitionKind {
    /// Toutes les formes du cœur, dans l'ordre où une bibliothèque les
    /// montre : les fondus, puis chaque famille avec ses quatre sens.
    pub const ALL: [Self; 23] = [
        Self::CrossFade,
        Self::DipToBlack,
        Self::DipToWhite,
        Self::Dissolve,
        Self::WipeFromLeft,
        Self::WipeFromRight,
        Self::WipeFromTop,
        Self::WipeFromBottom,
        Self::SlideFromLeft,
        Self::SlideFromRight,
        Self::SlideFromTop,
        Self::SlideFromBottom,
        Self::PushFromLeft,
        Self::PushFromRight,
        Self::PushFromTop,
        Self::PushFromBottom,
        Self::ZoomIn,
        Self::CircleOpen,
        Self::CircleClose,
        Self::Blur,
        Self::Pixelize,
        Self::CurtainHorizontal,
        Self::CurtainVertical,
    ];
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn every_kind_round_trips_through_json() -> TestResult {
        for kind in TransitionKind::ALL {
            let json = serde_json::to_string(&kind)?;
            assert_eq!(
                serde_json::from_str::<TransitionKind>(&json)?,
                kind,
                "{json}"
            );
        }
        assert_eq!(
            serde_json::to_string(&TransitionKind::WipeFromLeft)?,
            "\"WipeFromLeft\""
        );
        Ok(())
    }

    #[test]
    fn the_names_written_before_the_library_still_read() -> TestResult {
        // Les trois noms d'un projet d'avant SV-444, écrits à la main.
        for (json, kind) in [
            ("\"CrossFade\"", TransitionKind::CrossFade),
            ("\"DipToBlack\"", TransitionKind::DipToBlack),
            ("\"DipToWhite\"", TransitionKind::DipToWhite),
        ] {
            assert_eq!(serde_json::from_str::<TransitionKind>(json)?, kind);
        }
        Ok(())
    }

    #[test]
    fn an_extension_transition_is_written_as_its_reference() -> TestResult {
        let kind = TransitionKind::Extension(ExtensionTransition {
            extension: EffectToken::new("transitions-plus")?,
            transition: EffectToken::new("vent-droite")?,
        });
        let json = serde_json::to_string(&kind)?;
        assert_eq!(
            json,
            r#"{"extension":"transitions-plus","transition":"vent-droite"}"#
        );
        assert_eq!(serde_json::from_str::<TransitionKind>(&json)?, kind);
        Ok(())
    }

    #[test]
    fn an_unknown_core_name_is_not_read_as_an_extension() {
        assert!(serde_json::from_str::<TransitionKind>("\"Diagonal\"").is_err());
        let extra = r#"{"extension":"a","transition":"b","xfade":"custom"}"#;
        assert!(serde_json::from_str::<TransitionKind>(extra).is_err());
    }

    #[test]
    fn the_library_lists_each_kind_once() {
        let listed: HashSet<_> = TransitionKind::ALL.into_iter().collect();
        assert_eq!(listed.len(), TransitionKind::ALL.len());
    }
}
