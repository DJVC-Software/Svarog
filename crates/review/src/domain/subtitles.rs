//! Les sous-titres d'une langue, tels que `subtitles_get` les rend
//! (SV-354) : la langue, le mode et le style de leur piste, le texte
//! `SubRip` octet pour octet tel qu'il a été attaché, et chaque réplique
//! qu'il porte, lue dans le client (`srt.rs`).
//!
//! **La fenêtre ne sait pas quelles langues le projet porte.** Aucune
//! lecture du serveur ne les nomme : ni `timeline_inspect`, dont une piste
//! de sorte `subtitle` est une piste de la timeline et non l'index des
//! sous-titres, ni la ressource du projet, qui ne porte que le rang, la
//! timeline et les médias ; seul `subtitles_set` les rend, une fois écrit.
//! La langue se tape donc, et sa lecture est un appel comme un autre
//! ([`Review::caption`]) : il attend son tour, et rien d'autre ne part avant
//! sa réponse.
//!
//! **Une lecture ne suit pas l'agent.** Les sous-titres se relisent quand
//! une langue est validée, et après chaque correction (`correction.rs`) ;
//! une relecture de la scène ne les relit pas. Une correction calculée sur
//! un texte que l'agent a changé depuis n'écrit rien : sa garde le voit.
//!
//! **Ce qui ne se lit pas ne se montre pas** : un texte que le lecteur de
//! la fenêtre refuse, et que le serveur n'aurait donc pas attaché — réécrit
//! à la main sur le disque depuis —, est une réponse qui ne se lit pas.

mod correction;
mod lift;
mod restyle;
mod srt;
#[cfg(test)]
mod tests;

use serde::Deserialize;

use super::desk::Flight;
use super::{Call, Desk, Phase, Review};

pub use correction::{CueField, Rewrite};
pub use restyle::preset_name;
pub use srt::{Cue, Illegible};

/// Ce qu'un rendu fait des sous-titres d'une langue, dans les mots de
/// l'outil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleMode {
    /// Livrés à côté du fichier rendu.
    Sidecar,
    /// Incrustés dans l'image, dans leur style.
    BurnIn,
}

/// Le style de sous-titres incrustés, en pixels de l'image rendue.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SubtitleStyle {
    /// La police, telle que le poste du serveur la nomme.
    pub font: String,
    /// La hauteur de ses glyphes.
    pub size: u32,
    /// L'écart entre le bas du texte et le bas de l'image.
    pub margin: u32,
    /// Le modèle de style, sous son nom `snake_case` (SV-423) : recopié tel
    /// quel quand une correction réécrit la piste, pour qu'elle ne le perde
    /// pas. Absent d'un serveur d'avant lui.
    #[serde(default)]
    pub preset: Option<String>,
    /// Le surlignage mot à mot (SV-424), recopié de même ; absent d'un
    /// serveur d'avant lui.
    #[serde(default)]
    pub karaoke: Option<Highlight>,
    /// Les hauteurs par passage (SV-486), recopiées de même, et lues par le
    /// dessin ; absentes d'un serveur d'avant elles.
    #[serde(default)]
    pub positions: Vec<Height>,
}

/// Une hauteur de sous-titres sur un passage, dans les mots de
/// `subtitles_set` : ses bornes écrites par le serveur, le bas en pour cent.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Height {
    /// Le début, inclus.
    pub from: String,
    /// La fin, exclue.
    pub to: String,
    /// Le bas du texte, en pour cent de la hauteur depuis le haut.
    pub y: i32,
}

/// Le surlignage mot à mot, dans les mots de `subtitles_set`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Highlight {
    /// Les mots montrés ensemble, de 1 à 5.
    pub words_per_group: i32,
    /// La couleur du mot prononcé, `"#rrggbbaa"`.
    pub accent: String,
    /// L'échelle du mot prononcé, en pour cent.
    pub scale_percent: i32,
    /// L'entrée d'un groupe : `none`, `fade` ou `pop`.
    pub entrance: String,
    /// Les mots en majuscules, sans ponctuation.
    #[serde(default)]
    pub uppercase: bool,
    /// Le mot prononcé part plus gros et retombe.
    #[serde(default)]
    pub word_pop: bool,
    /// La largeur de ligne, en pour cent de l'image (SV-477) : recopiée
    /// pour qu'un changement de style ne la perde pas, et lue par le
    /// dessin de la fenêtre (SV-479). Absente d'un serveur d'avant elle.
    #[serde(default)]
    pub max_width_percent: Option<i32>,
}

/// La piste des sous-titres d'une langue : son mode, et son style s'ils
/// sont incrustés. Une correction la réécrit telle qu'elle a été lue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleTrack {
    /// Ce qu'un rendu en fait.
    pub mode: SubtitleMode,
    /// Son style ; `None` hors incrustation.
    pub style: Option<SubtitleStyle>,
}

/// Les sous-titres d'une langue, lus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subtitles {
    /// L'étiquette que le serveur rend, sa casse corrigée.
    pub(in crate::domain) language: String,
    pub(in crate::domain) track: SubtitleTrack,
    /// Le texte, tel que `subtitles_get` le rend.
    pub(in crate::domain) srt: String,
    cues: Vec<Cue>,
}

impl Subtitles {
    /// Les sous-titres de `language`, sur la piste `track`, que porte le
    /// texte `srt`.
    ///
    /// # Errors
    ///
    /// [`Illegible`] si `srt` n'est pas du `SubRip` que le serveur aurait
    /// attaché.
    pub fn read(language: String, track: SubtitleTrack, srt: String) -> Result<Self, Illegible> {
        let cues = srt::cues(&srt)?;
        Ok(Self {
            language,
            track,
            srt,
            cues,
        })
    }

    /// L'étiquette de leur langue, telle que le serveur l'écrit.
    #[must_use]
    pub fn language(&self) -> &str {
        &self.language
    }

    /// Chaque réplique, dans l'ordre du texte.
    #[must_use]
    pub fn cues(&self) -> &[Cue] {
        &self.cues
    }
}

impl Desk {
    /// Les derniers sous-titres lus, `None` avant la première lecture.
    #[must_use]
    pub fn subtitles(&self) -> Option<&Subtitles> {
        self.aside.subtitles.as_ref()
    }
}

impl Review {
    /// Fait lire les sous-titres de `language` : rend `subtitles_get` à
    /// envoyer, que la fenêtre tient désormais pour en vol.
    ///
    /// `None` sans scène montrée, ou tant qu'un appel attend sa réponse :
    /// le propriétaire valide de nouveau la langue une fois l'appel rendu.
    #[must_use]
    pub fn caption(&mut self, language: &str) -> Option<Call> {
        let Phase::Attached(desk) = &mut self.phase else {
            return None;
        };
        let call = desk
            .start(Flight::Captioning)
            .then(|| Call::Caption(language.to_owned()));
        self.follow.sent(call)
    }
}
