//! Ce que la vue dessine : une rangée par piste, des pavés libellés, des
//! fondus, des repères. Tout est placé en temps rationnel.

use serde::Deserialize;
use svarog_timeline::{
    ClipEffects, ColorGrade, ExtensionEffect, MarkerColor, Motion, Ratio, Stabilization, TimeRange,
    Timecode, TrackKind, Transform, TransitionKind, VideoEffects,
};

use super::page::ColorName;
use super::row::{Row, Spanned};
use super::title::Title;

/// L'identifiant d'une piste, en chaîne décimale, recopié tel que le
/// serveur l'écrit (ADR 0007) : la fenêtre ne le lit pas, elle le rend.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
pub struct TrackId(pub String);

/// L'identifiant d'un clip, d'un calque ou d'un marqueur, en chaîne
/// décimale, recopié tel que le serveur l'écrit (ADR 0007). Un seul
/// compteur les nomme tous côté serveur : deux éléments de familles
/// différentes ne portent jamais le même.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
pub struct ItemId(pub String);

/// L'identifiant d'un groupe de liens, en chaîne décimale, recopié tel que
/// le serveur l'écrit (ADR 0007, SV-268).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
pub struct LinkId(pub String);

/// Un pavé : un clip ou un calque, l'intervalle qu'il occupe sur sa piste
/// et ce qui le nomme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// L'identifiant que le serveur lui donne.
    pub id: ItemId,
    /// `[position, position + durée)` pour un clip, l'intervalle où il est
    /// visible pour un calque.
    pub span: TimeRange,
    /// Le nom du fichier de son média pour un clip, sinon l'identifiant de
    /// ce média ; le texte affiché pour un calque.
    pub label: String,
    /// Le groupe de liens d'un clip, `None` hors groupe ; toujours `None`
    /// pour un calque, le domaine ne liant que des clips.
    pub link: Option<LinkId>,
    /// La part de son média qu'un clip joue, de `source.start` sur
    /// `source.duration`, que le rognage redit au serveur (`seen`,
    /// SV-273) ; toujours `None` pour un calque, qui ne lit aucun média.
    pub source: Option<TimeRange>,
    /// La vitesse à laquelle un clip lit sa source, que l'inspecteur
    /// montre et change (SV-364) ; toujours `None` pour un calque.
    pub speed: Option<Ratio>,
    /// Le volume et les fondus d'un clip, que l'inspecteur change et que
    /// la timeline dessine (SV-391) ; toujours `None` pour un calque.
    pub sound: Option<Sound>,
    /// L'identifiant du média d'un clip, que la bande d'images et la forme
    /// d'onde demandent au serveur (SV-395) et que la copie recolle
    /// (SV-399) ; toujours `None` pour un calque.
    pub media: Option<String>,
    /// La transformation de l'image d'un clip, que l'inspecteur change
    /// (SV-396) ; toujours `None` pour un calque.
    pub transform: Option<Transform>,
    /// La correction de couleur de l'image d'un clip, que l'inspecteur
    /// change (SV-397) ; toujours `None` pour un calque.
    pub color: Option<ColorGrade>,
    /// L'habillage d'un calque, que la carte « Style du texte » change (SV-423) ;
    /// toujours `None` pour un clip, et pour un calque d'un serveur d'avant.
    pub title: Option<Title>,
    /// Les mouvements de caméra d'un clip, que la carte « Mouvement »
    /// change et que la timeline marque (SV-431) ; toujours `None` pour
    /// un calque.
    pub motion: Option<Motion>,
    /// Les effets de l'image d'un clip, que la carte « Effets » change
    /// (SV-446) ; toujours `None` pour un calque.
    pub video_effects: Option<VideoEffects>,
    /// Un clip lu à l'envers (SV-428) ; faux pour un calque.
    pub reverse: bool,
    /// Un clip figé, une image tenue (SV-428) ; faux pour un calque.
    pub freeze: bool,
    /// Les effets d'extension d'un clip, dans leur ordre (SV-510) ; vide
    /// pour un calque.
    pub extension_effects: Vec<ExtensionEffect>,
    /// La stabilisation d'un clip, que la carte « Stabilisation » change
    /// (SV-522) ; éteinte pour un calque.
    pub stabilization: Stabilization,
    /// Un clip actif : désactivé, il ne sort pas au rendu, et le mix en
    /// direct le tait (SV-469) ; vrai pour un calque.
    pub enabled: bool,
}

/// Le son propre d'un clip (SV-391).
///
/// Lu d'une page d'un serveur d'avant lui, il vaut 100 % sans fondu :
/// c'est ce que ce serveur rendait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Sound {
    /// Le volume, en centièmes du niveau du média.
    #[serde(default = "unity")]
    pub volume: u16,
    /// La durée du fondu d'entrée, en temps de piste.
    #[serde(default = "no_fade")]
    pub fade_in: Timecode,
    /// La durée du fondu de sortie, en temps de piste.
    #[serde(default = "no_fade")]
    pub fade_out: Timecode,
    /// Le panoramique, de −100 (gauche) à 100 (droite) ; absent d'un
    /// serveur d'avant SV-413, au centre.
    #[serde(default)]
    pub pan: i32,
    /// Les effets du son (SV-414) ; absents quand ils sont neutres, et
    /// d'un serveur d'avant SV-414.
    #[serde(default)]
    pub effects: ClipEffects,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            volume: unity(),
            fade_in: no_fade(),
            fade_out: no_fade(),
            pan: 0,
            effects: ClipEffects::NEUTRAL,
        }
    }
}

/// Le volume d'un clip qu'aucun réglage n'a touché.
const fn unity() -> u16 {
    100
}

/// La durée d'un fondu absent.
const fn no_fade() -> Timecode {
    Timecode::ZERO
}

impl Spanned for Block {
    fn span(&self) -> TimeRange {
        self.span
    }
}

/// Un fondu : la coupe qui le nomme, sa forme, et l'emprise de son
/// mélange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fade {
    /// La coupe qui le nomme : un fondu n'a pas d'identifiant, et une
    /// coupe n'en porte qu'un, qu'un fondu posé sur elle remplace.
    pub at: Timecode,
    /// Sa forme : un fondu, ou une forme de la bibliothèque (SV-444).
    pub kind: TransitionKind,
    /// L'emprise de son mélange, telle que
    /// [`Transition::footprint`](svarog_timeline::Transition::footprint)
    /// la calcule.
    pub footprint: TimeRange,
}

impl Spanned for Fade {
    fn span(&self) -> TimeRange {
        self.footprint
    }
}

/// Un marqueur : l'instant qu'il nomme, son libellé et sa catégorie.
///
/// Sa note n'est pas lue : la vue ne porte que des libellés.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Pin {
    /// L'identifiant que le serveur lui donne.
    pub id: ItemId,
    /// L'instant qu'il nomme.
    pub at: Timecode,
    /// Son libellé.
    pub label: String,
    /// Sa catégorie, que la vue traduit en teinte.
    #[serde(with = "ColorName")]
    pub color: MarkerColor,
}

/// Une piste, dans l'ordre d'empilement que le serveur rend, et ce qu'elle
/// porte.
///
/// Chaque rangée se lit par fenêtre ([`Row::within`]) : une vue ne dessine
/// que ce qu'elle montre.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "muette, verrouillée, en solo, guide : quatre réglages indépendants"
)]
pub struct Lane {
    /// L'identifiant que le serveur donne à la piste.
    pub track_id: TrackId,
    /// Sa nature.
    pub kind: TrackKind,
    /// Son nom.
    pub name: String,
    /// Vrai si la piste est muette : le rendu la tait.
    pub muted: bool,
    /// Vrai si la piste est verrouillée : le serveur y refuse toute
    /// écriture, en `track_locked`.
    pub locked: bool,
    /// Son volume, en pour cent du niveau de ses médias, de 0 à 400
    /// (SV-365).
    pub volume: u16,
    /// Vrai si la piste est en solo (SV-413).
    pub solo: bool,
    /// Son panoramique, de −100 (gauche) à 100 (droite) (SV-413).
    pub pan: i32,
    /// La piste sous laquelle elle baisse, s'il y en a une (SV-414).
    pub duck: Option<Ducking>,
    /// Vrai pour une piste guide (SV-485) : entendue en lecture, jamais
    /// rendue.
    pub guide: bool,
    /// Ses clips.
    pub clips: Row<Block>,
    /// Ses calques texte.
    pub layers: Row<Block>,
    /// Ses fondus.
    pub fades: Row<Fade>,
}

/// Une piste qui baisse sous une autre (SV-414) : de `depth` décibels
/// pendant les clips de `under`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Ducking {
    /// La piste qui parle.
    pub under: TrackId,
    /// De combien la piste baisse, en décibels, de 1 à 30.
    pub depth: i32,
}
