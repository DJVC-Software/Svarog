//! Les paramètres des trois outils du domaine `render` : `snake_case`,
//! `deny_unknown_fields`, une description par champ (ADR 0007).
//!
//! Ce que le schéma ne sait pas exprimer est déclaré `string` et validé
//! ici :
//!
//! - un `render_id` est la forme décimale de l'entier que la file a
//!   donné, lue par la grammaire unique de `tools/ids.rs` ; ce qui n'en a
//!   pas la forme est refusé par `invalid_id`, et ce qui l'a sans que la
//!   file le connaisse par `unknown_render` — c'est l'outil qui le voit,
//!   sur la file ;
//! - une langue est une étiquette BCP 47, lue par la porte unique de
//!   `tools/language.rs` : c'est la même que celle sous laquelle
//!   `subtitles_set` range la piste, et une seconde grammaire ici
//!   désignerait, à la longue, une autre piste que la sienne.
//!
//! **La pagination de `render_status` vit à côté** (`paging.rs`) : sa
//! page, sa borne et son curseur ont leur grammaire, leurs refus et leur
//! mesure de budget, dont les deux autres outils n'ont que faire.

use rmcp::schemars;
use serde::Deserialize;
use svarog_project::LanguageTag;
use svarog_render::{Fit, OutputPreset, RenderId, RenderOutput};

use crate::error::ToolError;
use crate::roots::Roots;
use crate::tools::ids;
use crate::tools::language;
use crate::tools::paths::{self, ToolPath};

use super::cover::CoverParams;
use super::variants::{Asked, Variant};

/// Paramètres de `render_start`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct StartParams {
    /// Fichier à écrire : absolu, dans la forme de l'OS du serveur, sous
    /// une racine autorisée du serveur ou son dossier temporaire ; son extension ne décide de rien,
    /// c'est `preset` qui dit le conteneur.
    pub(super) output: ToolPath,
    /// Forme de la sortie.
    pub(super) preset: Preset,
    /// Langue des sous-titres à porter, parmi celles que `subtitles_set` a
    /// attachées au projet ouvert : `"fr"`, `"sr-Latn"`. Absente, le rendu
    /// n'en porte aucun, même si le projet en attache une seule. Le mode —
    /// livrés à côté de la sortie, ou incrustés dans l'image — est celui de
    /// l'attache, et ne se redemande pas ici.
    #[serde(default)]
    pub(super) subtitle_language: Option<String>,
    /// Vrai : un projet d'un autre cadre que celui du préréglage est mis
    /// entier dans ce cadre, sans déformation, avec des bandes noires.
    /// Faux par défaut : il est refusé par `frame_mismatch`, qui nomme les
    /// deux cadres. Sans effet pour les préréglages youtube et prores,
    /// qui encodent le cadre du projet.
    #[serde(default)]
    pub(super) letterbox: bool,
    /// Les pistes que ce rendu tait, par nom (`"Musique"`) ou par
    /// identifiant : leur son quitte le mélange et la mesure du master,
    /// leur image reste, et ce qui baisse sous elles baisse encore. Le
    /// projet n'est pas touché. Un nom qu'aucune piste de son ne porte, ou
    /// que plusieurs portent, est refusé par `unknown_mute_track`, qui
    /// liste les pistes.
    #[serde(default)]
    pub(super) mute: Vec<String>,
    /// D'autres fichiers du même rendu, à côté de `output` :
    /// `<sortie>.<name>.<extension>`, chacun sous son seul `mute`. Au plus
    /// 8 ; la réponse les liste dans `renders`, chacun avec son
    /// `render_id`.
    #[serde(default)]
    pub(super) variants: Vec<Variant>,
    /// Vrai : écrit aussi un WAV flottant par piste qu'on entend et qui
    /// n'est pas tue, `<sortie>.stem.<piste>.wav` — gains, fondus et
    /// ducking compris, sans master, sur l'intervalle du rendu —, avant le
    /// fichier ; la réponse les liste dans `stems`.
    #[serde(default)]
    pub(super) stems: bool,
    /// Écrit aussi l'image de la timeline à `at`, au cadre du projet, en
    /// PNG : `<sortie>.cover.png`, avant le fichier ; `title` y est posé
    /// sous le modèle `preset`, dans la zone que l'interface du réseau du
    /// préréglage laisse libre. La réponse dit son chemin dans `cover`.
    #[serde(default)]
    pub(super) cover: Option<CoverParams>,
}

/// Les formes de sortie que l'outil publie.
///
/// Les formes nommées du domaine, et pas son encodage sur mesure :
/// celui-ci publierait dans `tools/list` les schémas du codec, du contrôle
/// de débit, du facteur de qualité, du codec audio et du conteneur, que
/// chaque session paie en tokens.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) enum Preset {
    /// H.264 1920 × 1080, AAC, MP4 : ce que `YouTube` recommande en HD.
    #[serde(rename = "youtube_1080p")]
    Youtube1080p,
    /// H.264 3840 × 2160, AAC, MP4 : ce que `YouTube` recommande en 4K.
    #[serde(rename = "youtube_2160p")]
    Youtube2160p,
    /// `ProRes` proxy, PCM, `QuickTime` : ce qu'un autre logiciel de
    /// montage reprend sans réencoder.
    #[serde(rename = "prores_proxy")]
    ProresProxy,
    /// `TikTok` : H.264 1080 × 1920 à 10 Mbit/s, AAC 128 kbit/s, MP4, à la
    /// cadence du projet.
    #[serde(rename = "tiktok")]
    Tiktok,
    /// Instagram Reels : le même encodage.
    #[serde(rename = "reels")]
    Reels,
    /// `YouTube` Shorts : le même encodage.
    #[serde(rename = "shorts")]
    Shorts,
    /// Le même encodage en 1080 × 1080.
    #[serde(rename = "square_1080")]
    Square1080,
}

/// Paramètres de `render_cancel`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct CancelParams {
    /// Identifiant du rendu à arrêter, tel que `render_start` l'a rendu.
    pub(super) render_id: String,
}

impl Preset {
    /// Le nom que le schéma publie, que le relevé des réseaux reprend
    /// (`networks.json`).
    pub(super) const fn name(&self) -> &'static str {
        match self {
            Self::Youtube1080p => "youtube_1080p",
            Self::Youtube2160p => "youtube_2160p",
            Self::ProresProxy => "prores_proxy",
            Self::Tiktok => "tiktok",
            Self::Reels => "reels",
            Self::Shorts => "shorts",
            Self::Square1080 => "square_1080",
        }
    }

    /// La forme du domaine que ce membre nomme.
    const fn domain(&self) -> OutputPreset {
        match self {
            Self::Youtube1080p => OutputPreset::YouTube1080p,
            Self::Youtube2160p => OutputPreset::YouTube2160p,
            Self::ProresProxy => OutputPreset::ProResProxy,
            Self::Tiktok => OutputPreset::TikTok,
            Self::Reels => OutputPreset::Reels,
            Self::Shorts => OutputPreset::Shorts,
            Self::Square1080 => OutputPreset::Square1080,
        }
    }
}

impl StartParams {
    /// La sortie demandée, jugée contre les racines autorisées.
    ///
    /// **`empty_output_path` n'est plus atteignable depuis MCP**, et sans
    /// condition : la chaîne vide n'est pas un chemin absolu, la garde
    /// n'admet que cette forme, donc `""` est refusé par
    /// `path_outside_roots` — y compris sans `--root`, où la racine est le
    /// répertoire courant. Le refus du domaine reste pour la CLI, qui ne
    /// passe pas par cette garde ; une seconde règle écrite ici finirait
    /// par diverger de la sienne, et le refus unique est ce que le ticket
    /// demande.
    ///
    /// # Errors
    ///
    /// `path_outside_roots` si la sortie ne tombe ni sous une racine ni
    /// sous le dossier provisoire (SV-491).
    pub(super) fn output(&self, roots: &Roots) -> Result<RenderOutput, ToolError> {
        let output = paths::output(&self.output, roots, "output")?;
        Ok(RenderOutput {
            path: output.into_path(),
            preset: self.preset.domain(),
            // L'encodeur matériel (SV-083) attend encore l'outil qui le
            // montrera.
            prefer_hardware: false,
            // La piste est cherchée dans le projet ouvert, que ces
            // paramètres-ci n'atteignent pas : c'est `job()` qui la pose
            // (`render/subtitles.rs`).
            subtitles: None,
            fit: if self.letterbox {
                Fit::Letterbox
            } else {
                Fit::Exact
            },
        })
    }

    /// Ce que l'appel demande en plus du fichier (`variants.rs`).
    pub(super) fn asked(&self) -> Asked<'_> {
        Asked {
            mute: &self.mute,
            variants: &self.variants,
            stems: self.stems,
        }
    }

    /// L'étiquette des sous-titres demandés, s'il y en a.
    ///
    /// **Jamais implicite.** Une piste unique n'est pas prise d'office :
    /// un rendu long dont le résultat changerait parce qu'un second
    /// `subtitles_set` a eu lieu entre-temps est un piège, et le refuser
    /// ensuite demanderait un code de plus pour une ambiguïté qui, ici,
    /// n'existe pas.
    ///
    /// # Errors
    ///
    /// `invalid_language` si la chaîne n'est pas une étiquette du
    /// sous-ensemble admis.
    pub(super) fn subtitle_language(&self) -> Result<Option<LanguageTag>, ToolError> {
        self.subtitle_language
            .as_deref()
            .map(|written| language::read(written, "subtitle_language"))
            .transpose()
    }
}

impl CancelParams {
    /// Le rendu à arrêter.
    ///
    /// # Errors
    ///
    /// `invalid_id` si `render_id` n'est pas la forme décimale d'un
    /// entier.
    pub(super) fn id(&self) -> Result<RenderId, ToolError> {
        ids::read(&self.render_id, "render_id")
    }
}

#[cfg(test)]
mod tests {
    use super::Preset;

    /// Le nom que le relevé des réseaux lit est celui que le schéma
    /// publie : un renommage d'un côté seul taierait les avertissements.
    #[test]
    fn each_preset_name_reads_back_as_the_same_member() -> Result<(), serde_json::Error> {
        let names = [
            "youtube_1080p",
            "youtube_2160p",
            "prores_proxy",
            "tiktok",
            "reels",
            "shorts",
            "square_1080",
        ];
        for name in names {
            let preset: Preset = serde_json::from_value(name.into())?;
            assert_eq!(preset.name(), name);
        }
        Ok(())
    }
}
