//! Les pistes de sous-titres qu'un projet porte : une par langue, et ce
//! qu'un rendu doit en faire.
//!
//! **Le fichier ne porte que l'index ; le texte vit à côté.** Un `.srt`
//! d'un quart d'heure de parole pèse plus que le projet entier, et
//! [`Autosave::record`](crate::Autosave::record) réécrit le fichier
//! *entier* après chaque commande d'édition : le texte échappé dans le
//! JSON serait recopié à chaque coupe. L'ADR 0005, « Le répertoire
//! frère », réserve `<nom>.svarog.d/` à ce qui est lourd, et c'est là que
//! le texte est posé (`io/sibling.rs`).
//!
//! **Le chemin n'est pas écrit non plus : il est dérivé.** Une piste est
//! rangée sous son étiquette de langue, et son fichier est
//! `<répertoire frère>/subtitles/<langue>.srt`, une fonction pure du
//! chemin du projet et de la langue. Deux conséquences voulues : un
//! `.svarog` forgé ne peut nommer aucun chemin de sous-titres — il n'y a
//! pas de second site de [`PathGuard`](crate::PathGuard) à tenir dans
//! `io/load.rs` —, et rien n'a à décider de la forme relative d'un chemin
//! d'artefact, que l'ADR 0005 ne tranche que pour les médias.
//!
//! **Le mode est un type du projet, pas celui du rendu.** `svarog-project`
//! ne dépend pas de `svarog-render` : une tranche verticale n'en importe
//! pas une autre, et c'est l'adaptateur MCP qui fait correspondre l'un à
//! l'autre, comme il le fait déjà du preset de sortie.
//!
//! **Le répertoire frère est celui du fichier ouvert.** `subtitle_file` le
//! dérive du chemin par lequel le projet a été ouvert, sans rien retrancher
//! à son nom : un projet repris par sa sauvegarde automatique — ouvrir
//! `projet.autosave.svarog`, qui est un fichier de projet comme un autre
//! (`io/autosave.rs`) — cherche donc son texte sous
//! `projet.autosave.svarog.d/`, que rien n'a jamais écrit. L'index des
//! pistes, lui, est dans le fichier repris : `subtitles_get` refuse alors
//! par `unreadable_subtitles`, et un rendu qui nomme cette langue échoue
//! sur un fichier absent. **Retrancher l'infixe serait pire** : deux
//! projets, `projet.autosave.svarog` ouvert pour lui-même et `projet.svarog`,
//! partageraient alors un même répertoire frère, et une attache écraserait
//! l'autre en silence. Le piège est donc nommé ici et ticketé (SV-278), non
//! contourné ; `crates/project/tests/service/subtitles.rs` le mesure.

use std::collections::BTreeMap;
use std::fmt;
use std::num::NonZeroU32;

use serde::de::{Error as _, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use svarog_speech::LanguageTag;
use svarog_timeline::{CaptionHeight, Karaoke, TextPreset};

/// Une piste de sous-titres attachée au projet : ce qu'un rendu fait du
/// fichier de cette langue.
///
/// La langue n'est pas un champ : c'est la clé sous laquelle le projet
/// range la piste, et l'écrire deux fois laisserait les deux diverger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SubtitleTrack {
    /// Livrés à côté de la sortie, ou incrustés dans l'image.
    pub mode: SubtitleMode,
}

/// Ce que le rendu fait du fichier de sous-titres.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SubtitleMode {
    /// Le `.srt` livré à côté du fichier de sortie : l'image n'est pas
    /// touchée, c'est le lecteur qui affiche ou non.
    Sidecar,
    /// Incrustés dans l'image, au style donné : l'image porte le texte,
    /// aucun lecteur n'a à le savoir.
    BurnIn {
        /// Police, taille et marge du texte incrusté.
        style: SubtitleStyle,
    },
}

/// Style d'un sous-titre incrusté.
///
/// Aucun défaut : la police est celle que le poste a, et en inventer une
/// serait inventer ce que fontconfig y trouve. Le style est donc donné
/// avec le mode, ou le mode n'est pas `BurnIn`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SubtitleStyle {
    /// Nom de la police, tel que fontconfig la nomme.
    pub font: String,
    /// Hauteur de la police, en pixels de l'image rendue.
    pub size: NonZeroU32,
    /// Distance entre le bas du texte et le bas de l'image, en pixels.
    pub margin: u32,
    /// Modèle de style du texte (SV-423) : couleurs, contour, ombre, fond,
    /// gras. Absent, le blanc contouré de noir d'avant, et le champ ne
    /// s'écrit pas : une piste d'avant se relit et se réécrit à l'octet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<TextPreset>,
    /// Le surlignage mot à mot (SV-424) : groupes de mots, mot prononcé
    /// surligné, entrée animée. Absent, la réplique entière, et le champ
    /// ne s'écrit pas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub karaoke: Option<Karaoke>,
    /// Les hauteurs par passage (SV-486) : posées à la main, ou choisies
    /// pour éviter un sujet qui bouge. Vide, la marge seule, et le champ
    /// ne s'écrit pas.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub positions: Vec<CaptionHeight>,
}

/// L'index des pistes tel qu'un fichier le porte, deux graphies d'une même
/// étiquette refusées.
///
/// `{"fr": …, "FR": …}` sont deux clés JSON **distinctes** : aucune
/// détection de clé en double ne joue, ni par le texte ni par une valeur
/// intermédiaire. Mais [`LanguageTag`] se remet en forme à la
/// désérialisation, les deux donnent `fr`, et une insertion ordinaire
/// garderait la dernière sans un mot — une donnée perdue en silence, ce que
/// l'ADR 0005 refuse. C'est le premier index du fichier dont la clé soit à
/// la fois écrite à la main et normalisée ; celui des médias est clé par un
/// entier, qui ne s'effondre pas. Le refus est celui du glossaire pour ses
/// doublons : [`Error::Json`](crate::Error::Json), avec la langue fautive.
pub(crate) fn index<'de, D>(
    deserializer: D,
) -> Result<BTreeMap<LanguageTag, SubtitleTrack>, D::Error>
where
    D: Deserializer<'de>,
{
    deserializer.deserialize_map(Index)
}

/// Le visiteur de [`index`].
struct Index;

impl<'de> Visitor<'de> for Index {
    type Value = BTreeMap<LanguageTag, SubtitleTrack>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("des pistes de sous-titres par étiquette de langue")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Self::Value, A::Error> {
        let mut tracks = BTreeMap::new();
        while let Some((language, track)) = entries.next_entry::<LanguageTag, SubtitleTrack>()? {
            if tracks.insert(language.clone(), track).is_some() {
                return Err(A::Error::custom(format!(
                    "langue « {language} » en double dans les sous-titres"
                )));
            }
        }
        Ok(tracks)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn style() -> Result<SubtitleStyle, Box<dyn StdError>> {
        Ok(SubtitleStyle {
            positions: Vec::new(),
            font: "DejaVu Sans".to_owned(),
            size: NonZeroU32::new(48).ok_or("taille nulle")?,
            margin: 40,
            preset: None,
            karaoke: None,
        })
    }

    #[test]
    fn both_modes_round_trip_through_the_written_form() -> TestResult {
        let sidecar = SubtitleTrack {
            mode: SubtitleMode::Sidecar,
        };
        let json = serde_json::to_string(&sidecar)?;
        assert_eq!(json, r#"{"mode":"Sidecar"}"#);
        assert_eq!(serde_json::from_str::<SubtitleTrack>(&json)?, sidecar);
        let burnt = SubtitleTrack {
            mode: SubtitleMode::BurnIn { style: style()? },
        };
        let json = serde_json::to_string(&burnt)?;
        assert_eq!(
            json,
            r#"{"mode":{"BurnIn":{"style":{"font":"DejaVu Sans","size":48,"margin":40}}}}"#
        );
        assert_eq!(serde_json::from_str::<SubtitleTrack>(&json)?, burnt);
        Ok(())
    }

    /// Une piste porte son mode et rien d'autre : ni la langue, qui est sa
    /// clé, ni le chemin de son fichier, qui est dérivé.
    #[test]
    fn a_track_refuses_a_language_a_path_a_zero_size_and_an_unknown_mode() {
        let refused =
            serde_json::from_str::<SubtitleTrack>(r#"{"mode":"Sidecar","language":"sr"}"#);
        assert!(
            refused.is_err_and(|error| error.to_string().starts_with("unknown field `language`")),
            "la langue est la clé de la piste"
        );
        let refused =
            serde_json::from_str::<SubtitleTrack>(r#"{"mode":"Sidecar","path":"sr.srt"}"#);
        assert!(
            refused.is_err_and(|error| error.to_string().starts_with("unknown field `path`")),
            "le chemin est dérivé, jamais écrit"
        );
        let refused =
            serde_json::from_str::<SubtitleStyle>(r#"{"font":"Arial","size":0,"margin":0}"#);
        assert!(refused.is_err(), "une police de hauteur nulle n'écrit rien");
        let refused = serde_json::from_str::<SubtitleMode>(r#""Embedded""#);
        assert!(
            refused.is_err_and(|error| error.to_string().starts_with("unknown variant")),
            "les modes sont fermés : à côté ou incrustés"
        );
    }
}
