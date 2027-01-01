//! Une page de `timeline_inspect` et une page de `media_list`, dans la
//! forme du fil (ADR 0007), jugées à la lecture.
//!
//! Le contrat est le JSON des outils, pas les types du serveur : une page
//! ne lit que ce que la vue dessine et ce que ses poignées doivent savoir
//! pour ne pas mentir — la cadence, le verrou d'une piste, le groupe de
//! liens d'un clip (SV-268), la `source` d'un clip, que le rognage redit
//! au serveur (`seen`, SV-344) —, ce que la lecture doit savoir pour ne
//! pas mêler deux états, le rang d'historique du résumé (SV-269,
//! `rank.rs`), et ce que l'écran montre du projet (SV-349) : la
//! résolution, `muted`, la durée d'un média, la vitesse d'un clip, que
//! l'inspecteur change (SV-364). Elle ignore le reste : les `*_display`,
//! les comptes du résumé, `enabled`, la note d'un marqueur. Chaque temps,
//! et une vitesse, se lit en rationnel, `"num/den"`, jamais par affichage.
//!
//! La cadence, le verrou et la `source` sont exigés : une page qui ne les
//! porte pas ne se décode pas, plutôt que de laisser croire une piste
//! ouverte, une grille de trames qui n'est pas celle du projet, ou un clip
//! lu que le serveur ne reconnaîtrait pas. Un groupe de liens absent se lit
//! nul, comme le serveur l'écrit hors groupe.
//!
//! **Une page lue est une page valide.** Un clip ou un calque sans durée,
//! un fondu dont l'emprise ne se calcule pas, ne se décodent pas : le
//! décodage est la frontière, et la scène n'a plus rien à juger du temps.
//!
//! Piège : un intervalle rendu porte trois bornes, et le serveur calcule
//! `end`. Seuls `start` et `duration` sont lus, les deux champs que le
//! domaine écrit d'un `TimeRange` : lire les trois obligerait à juger leur
//! accord, et un désaccord n'aurait pas de gagnant.

mod clip;
mod effects;
mod rank;
mod shape;

use serde::Deserialize;
use svarog_timeline::{
    Error, FrameRate, MarkerColor, Master, TimeRange, Timecode, TrackKind, Transition,
    TransitionKind,
};

use super::facts::Resolution;
use super::item::{Block, Ducking, Fade, ItemId, Pin, TrackId};
use super::title::{Title, TitleWire};
pub(super) use clip::ClipEntry;
pub(super) use rank::Rank;
pub(crate) use shape::ShapeName;

/// Une page de `timeline_inspect` : le résumé, puis la tranche de la suite
/// que la page porte, et le curseur de la suivante.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Page {
    /// La durée de la timeline entière, que ni la page ni `range` ne
    /// filtrent.
    pub(super) duration: Timecode,
    /// La cadence du projet, fixée à sa création.
    pub(super) frame_rate: FrameRate,
    pub(super) resolution: Resolution,
    /// Le master du projet (SV-475), absent de la page qui n'en a pas.
    #[serde(default, deserialize_with = "super::facts::master")]
    pub(super) master: Master,
    pub(super) tracks: Vec<Summary>,
    pub(super) clips: Vec<ClipEntry>,
    pub(super) layers: Vec<LayerEntry>,
    pub(super) transitions: Vec<FadeEntry>,
    pub(super) markers: Vec<Pin>,
    pub(super) next_cursor: Option<String>,
    /// Le rang d'historique du résumé, au même niveau que lui sur le fil.
    #[serde(flatten)]
    pub(super) rank: Rank,
}

/// Une page de `media_list` : le nom de fichier et la durée de chaque
/// média.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MediaPage {
    pub(super) media: Vec<MediaRow>,
    pub(super) next_cursor: Option<String>,
}

/// Ce qui se lit page après page, jusqu'à la dernière : la lecture suit
/// le curseur (`client/read.rs`), l'assemblage juge qu'elle est entière.
pub(crate) trait Paged {
    /// Le curseur de la page suivante, recopié tel que le serveur l'écrit ;
    /// `None` sur la dernière.
    fn next_cursor(&self) -> Option<&str>;

    /// Vrai si une page suit celle-ci.
    fn continues(&self) -> bool {
        self.next_cursor().is_some()
    }

    /// Faux si `self` a été lue sur un autre état que `first`, la première
    /// page de sa lecture, autant que le rang d'historique le dit (`rank.rs`).
    /// Une page qui ne porte pas de rang, celle du catalogue, n'en dit rien.
    fn same_rank(&self, _first: &Self) -> bool {
        true
    }
}

impl Page {
    /// Chaque clip puis chaque calque de la page : sa piste, son
    /// identifiant, et l'intervalle qu'il occupe.
    pub(in crate::domain) fn placed(&self) -> impl Iterator<Item = (&TrackId, &ItemId, TimeRange)> {
        let clips = self.clips.iter().map(|it| (&it.track_id, &it.id, it.span));
        let layers = self.layers.iter();
        clips.chain(layers.map(|it| (&it.track_id, &it.block.id, it.block.span)))
    }
}

impl Paged for Page {
    fn next_cursor(&self) -> Option<&str> {
        self.next_cursor.as_deref()
    }

    fn same_rank(&self, first: &Self) -> bool {
        self.rank == first.rank
    }
}

impl Paged for MediaPage {
    fn next_cursor(&self) -> Option<&str> {
        self.next_cursor.as_deref()
    }
}

/// Une piste du résumé.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "muette, verrouillée, en solo, guide : quatre réglages indépendants"
)]
pub(super) struct Summary {
    pub(super) track_id: TrackId,
    #[serde(with = "KindName")]
    pub(super) kind: TrackKind,
    pub(super) name: String,
    pub(super) muted: bool,
    pub(super) locked: bool,
    /// Absent d'un serveur d'avant SV-365 : ses pistes sont à 100 %.
    #[serde(default = "unity")]
    pub(super) volume: u16,
    /// Absents d'un serveur d'avant SV-413 : hors solo, au centre.
    #[serde(default)]
    pub(super) solo: bool,
    #[serde(default)]
    pub(super) pan: i32,
    /// Absent sans ducking, et d'un serveur d'avant SV-414.
    #[serde(default)]
    pub(super) duck: Option<Ducking>,
    /// Absent d'un serveur d'avant SV-485 : aucune piste guide.
    #[serde(default)]
    pub(super) guide: bool,
}

/// Le volume d'une piste qui n'en dit pas.
const fn unity() -> u16 {
    100
}

/// Un média, le nom du fichier où il a été vu pour la dernière fois,
/// `null` pour un chemin qui n'en a pas, et sa durée.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(super) struct MediaRow {
    pub(super) id: String,
    pub(super) file_name: Option<String>,
    pub(super) duration: Timecode,
    /// La recette et l'état d'un média généré (SV-513) ; absente d'un
    /// autre média, et d'un serveur d'avant elle.
    #[serde(default)]
    pub(super) generated: Option<super::Generation>,
}

/// Un calque texte et sa piste, déjà pavé : son libellé est son texte.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "LayerWire")]
pub(super) struct LayerEntry {
    pub(super) track_id: TrackId,
    pub(super) block: Block,
}

#[derive(Deserialize)]
struct LayerWire {
    id: ItemId,
    track_id: TrackId,
    range: Bounds,
    content: String,
    /// Le style, l'ancre et la position (SV-423), absents d'un serveur
    /// d'avant lui.
    #[serde(flatten)]
    title: Option<TitleWire>,
}

/// Un intervalle rendu, par les deux bornes qui l'écrivent.
#[derive(Deserialize)]
struct Bounds {
    pub(super) start: Timecode,
    pub(super) duration: Timecode,
}

impl TryFrom<LayerWire> for LayerEntry {
    type Error = Error;

    fn try_from(wire: LayerWire) -> Result<Self, Error> {
        let span = TimeRange::new(wire.range.start, wire.range.duration)?;
        let title = wire
            .title
            .map(|title| Title::read(title, &wire.id, span, &wire.content));
        Ok(Self {
            track_id: wire.track_id,
            block: Block {
                id: wire.id,
                span,
                label: wire.content,
                link: None,
                source: None,
                speed: None,
                sound: None,
                media: None,
                transform: None,
                color: None,
                title,
                motion: None,
                video_effects: None,
                reverse: false,
                freeze: false,
                extension_effects: Vec::new(),
                enabled: true,
            },
        })
    }
}

/// Un fondu et sa piste : sa coupe, et l'emprise de son mélange.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "FadeWire")]
pub(super) struct FadeEntry {
    pub(super) track_id: TrackId,
    pub(super) fade: Fade,
}

#[derive(Deserialize)]
struct FadeWire {
    track_id: TrackId,
    /// La coupe qui le nomme : un fondu n'a pas d'identifiant.
    at: Timecode,
    #[serde(with = "ShapeName")]
    kind: TransitionKind,
    duration: Timecode,
}

impl TryFrom<FadeWire> for FadeEntry {
    type Error = Error;

    /// L'emprise vient du domaine, jamais d'un calcul d'ici : la moitié de
    /// chaque côté de la coupe est une règle, et elle ne s'écrit qu'une
    /// fois (`svarog_timeline::Transition::footprint`).
    fn try_from(wire: FadeWire) -> Result<Self, Error> {
        let fade = Transition {
            kind: wire.kind,
            duration: wire.duration,
        };
        Ok(Self {
            track_id: wire.track_id,
            fade: Fade {
                at: wire.at,
                kind: wire.kind,
                footprint: fade.footprint(wire.at)?,
            },
        })
    }
}

// Les énumérations du domaine sous leurs noms du fil : le domaine les
// sérialise sous leurs noms Rust (`"CrossFade"`), le serveur en
// `snake_case` (`"cross_fade"`, `crates/mcp/src/tools/timeline/items.rs`).
// Une valeur que le fil ajouterait ne se décode pas : la page est refusée
// plutôt que dessinée sous une autre nature.

#[derive(Deserialize)]
#[serde(remote = "TrackKind", rename_all = "snake_case")]
enum KindName {
    Video,
    Audio,
    Subtitle,
    Text,
}

#[derive(Deserialize)]
#[serde(remote = "MarkerColor", rename_all = "snake_case")]
pub(super) enum ColorName {
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
    White,
}
