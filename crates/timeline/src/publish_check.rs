//! Avant de publier (SV-439) : des conseils pour un réseau visé, chacun
//! vérifié sur le projet, avec l'endroit du montage qu'il concerne.
//!
//! **Des conseils, pas des règles.** Les points vérifiés sont ceux sur
//! lesquels les sources de 2026 s'accordent
//! (`docs/analyse/algorithmes-2026.md`) ; les plateformes n'en publient
//! presque aucun. Les seuils chiffrés (plage de durée, zones couvertes
//! par l'interface) sont des approximations courantes, jamais des
//! limites officielles : le texte de chaque conseil le dit, et rien ne
//! refuse l'export.
//!
//! **Ce que le domaine ne voit pas lui est donné** ([`Brief`]) : les
//! sous-titres, dont le texte vit à côté du projet ; les noms des fichiers
//! des médias et ceux qui sont des voix de synthèse ; le mot-clé du sujet
//! et la légende du post, que seul l'auteur connaît ; ce que les
//! métadonnées des médias trahissent de leur provenance ; les posts déjà
//! publiés depuis Svarog, que Diffusion connaît. Ce qui ne se vérifie pas
//! sur le projet est rendu [`Verdict::Unknown`], jamais deviné.

mod cover;
mod form;
mod lift;
mod network;
mod opening;
mod origin;
mod repost;
mod safe;
#[cfg(test)]
mod tests;
mod zone;

use crate::error::Error;
use crate::ids::{ClipId, LayerId, MediaId};
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::TrackKind;

pub use cover::{COVER_FONTS, Cover, Glyphs, cover_title};
pub use lift::{Caption, Lift, caption_alerts, lift};
pub use network::Network;
pub use safe::{subject_alerts, title_spots};
pub use zone::{Area, Avoid, Spot, SubtitleBand};

/// Ce sur quoi porte un conseil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Topic {
    /// Du texte ou de la voix dès la première seconde.
    Opening,
    /// Un message lisible sans le son.
    SilentText,
    /// Le mot-clé du sujet tôt à l'écran et dans la légende.
    Keyword,
    /// Une durée dans la plage usuelle du format.
    Duration,
    /// Une fin qui enchaîne sur le début (facultatif).
    Loop,
    /// Les titres hors des zones que l'interface du réseau couvre.
    SafeZone,
    /// Aucun filigrane d'une autre plateforme.
    Watermark,
    /// La même vidéo déjà publiée telle quelle ailleurs.
    Originality,
    /// La déclaration d'un contenu généré par IA.
    AiLabel,
}

impl Topic {
    /// Le code publié du conseil.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Opening => "opening",
            Self::SilentText => "silent_text",
            Self::Keyword => "keyword",
            Self::Duration => "duration",
            Self::Loop => "loop",
            Self::SafeZone => "safe_zone",
            Self::Watermark => "watermark",
            Self::Originality => "originality",
            Self::AiLabel => "ai_label",
        }
    }
}

/// Ce que la vérification a trouvé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Le projet suit le conseil.
    Good,
    /// Le projet ne le suit pas : à revoir avant de publier.
    Review,
    /// Rien sur le projet ne permet de le dire.
    Unknown,
}

impl Verdict {
    /// Le code publié du verdict.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Good => "ok",
            Self::Review => "review",
            Self::Unknown => "unknown",
        }
    }
}

/// Un conseil vérifié : ce qu'il dit du projet, et où le voir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tip {
    /// Ce sur quoi il porte.
    pub topic: Topic,
    /// Ce que la vérification a trouvé.
    pub verdict: Verdict,
    /// Ce qu'il dit, en une phrase.
    pub note: String,
    /// L'instant du montage concerné.
    pub at: Timecode,
    /// Les clips concernés.
    pub clips: Vec<ClipId>,
    /// Les calques de texte concernés.
    pub layers: Vec<LayerId>,
    /// Les places conseillées des textes à déplacer (SV-477).
    pub spots: Vec<Spot>,
}

/// Un sous-titre : quand il s'affiche, et ce qu'il dit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    /// Quand il s'affiche, sur la timeline.
    pub span: TimeRange,
    /// Ce qu'il dit.
    pub text: String,
}

/// Un média du projet tel que le conseil le juge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Son identifiant.
    pub media: MediaId,
    /// Le nom de son fichier.
    pub name: String,
    /// Vrai pour un contenu généré : une voix de synthèse, ou un média
    /// marqué synthétique (SV-474).
    pub synthesized: bool,
    /// Ce que ses métadonnées trahissent d'une autre plateforme, si
    /// l'adaptateur y a lu une trace connue.
    pub mark: Option<Mark>,
    /// L'identité de son contenu, telle que l'adaptateur la compare à
    /// celle des fichiers publiés ; `None` s'il ne la connaît pas.
    pub print: Option<String>,
}

/// La trace d'une plateforme dans les métadonnées d'un média : un
/// constat sur le fichier, pas sur l'image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    /// Le réseau qu'elle trahit ; `None` pour une plateforme ou un outil
    /// qui n'est aucun des réseaux visés (`CapCut`, Snapchat), dont le
    /// logo gêne partout.
    pub network: Option<Network>,
    /// Ce qui a été lu, tel que le conseil le cite.
    pub trace: String,
}

/// Un post déjà publié depuis Svarog, tel que Diffusion le connaît.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    /// Le réseau où il est paru, en clair.
    pub network: String,
    /// Le jour de sa publication, en clair.
    pub day: String,
    /// Vrai s'il vient du projet ouvert.
    pub same_project: bool,
    /// L'identité du fichier publié, comparée à celle des médias.
    pub print: Option<String>,
}

/// Ce que le domaine ne lit pas sur la timeline.
#[derive(Debug, Clone, Copy)]
pub struct Brief<'a> {
    /// Le réseau visé.
    pub network: Network,
    /// Les sous-titres du projet.
    pub cues: &'a [Cue],
    /// Les médias du projet.
    pub sources: &'a [Source],
    /// Le mot-clé du sujet, s'il est donné.
    pub keyword: Option<&'a str>,
    /// La légende du post, si elle est donnée.
    pub caption: Option<&'a str>,
    /// Les zones qu'aucun texte ne doit couvrir (SV-478).
    pub avoid: &'a [Avoid],
    /// La bande des sous-titres incrustés, s'il y en a.
    pub subtitles: Option<SubtitleBand>,
    /// Les posts publiés depuis Svarog ; `None` si Diffusion n'en a rien
    /// dit.
    pub published: Option<&'a [Published]>,
}

/// Les conseils pour `brief.network`, toujours les mêmes, dans le même
/// ordre.
///
/// # Errors
///
/// [`Error::Overflow`] si une borne de clip sort de l'étendue des
/// instants.
pub fn advise(timeline: &Timeline, brief: &Brief<'_>) -> Result<Vec<Tip>, Error> {
    let texts = texts(timeline, brief.cues);
    let voices = opening::voices(timeline)?;
    Ok(vec![
        opening::opening(&texts, &voices),
        opening::silent_text(timeline, brief.cues, &voices),
        opening::keyword(&texts, brief),
        form::duration(timeline, brief.network),
        form::looping(timeline)?,
        safe::safe_zone(timeline, brief),
        origin::watermark(timeline, brief)?,
        repost::originality(timeline, brief)?,
        origin::ai_label(timeline, brief.sources)?,
    ])
}

/// Un texte à l'écran : titre ou sous-titre.
struct Text<'a> {
    start: Timecode,
    words: &'a str,
    layer: Option<LayerId>,
}

/// Les titres puis les sous-titres, par début.
fn texts<'a>(timeline: &'a Timeline, cues: &'a [Cue]) -> Vec<Text<'a>> {
    let mut texts: Vec<Text<'a>> = timeline
        .tracks()
        .iter()
        .filter(|track| track.kind() == TrackKind::Text)
        .flat_map(crate::track::Track::layers)
        .map(|layer| Text {
            start: layer.range.start(),
            words: layer.content(),
            layer: Some(layer.id),
        })
        .collect();
    texts.extend(cues.iter().map(|cue| Text {
        start: cue.span.start(),
        words: &cue.text,
        layer: None,
    }));
    texts.sort_by_key(|text| text.start);
    texts
}

/// `at` en secondes, au dixième, à la française : « 1,2 s ».
fn seconds(at: Timecode) -> String {
    let tenths = i128::from(at.num()) * 10 / i128::from(at.den().get());
    format!("{},{} s", tenths / 10, tenths.rem_euclid(10))
}

/// Un conseil sans clip ni calque.
fn tip(topic: Topic, verdict: Verdict, note: String, at: Timecode) -> Tip {
    Tip {
        topic,
        verdict,
        note,
        at,
        clips: Vec::new(),
        layers: Vec::new(),
        spots: Vec::new(),
    }
}
