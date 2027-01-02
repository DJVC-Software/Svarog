//! La ressource du projet ouvert, `svarog://project/current` (SV-156), telle
//! que la scène la lit : une seule réponse, écrite par le serveur sous une
//! seule prise du verrou du projet, donc un seul état, quelles que soient
//! les sessions qui écrivent (ADR 0016). Une lecture par pages de
//! `timeline_inspect` reprend le verrou à chaque page, et une écriture
//! tombée entre deux pages la périme (Écarts de SV-240).
//!
//! **La timeline est relue par le domaine lui-même**, dans la forme du
//! fichier de projet que la ressource écrit, et comme le chargement d'un
//! projet la relit : sans les règles que `Timeline::validate` rapporte
//! ([`Unvalidated`]). Le serveur sert un projet ouvert malgré ses
//! violations, deux clips qui se chevauchent par exemple
//! (`svarog_project::load`), et la lecture par pages le montrait : relue
//! avec ses règles, la même timeline ne se décoderait plus, et la fenêtre
//! ne montrerait plus ce projet. Ce que la structure ne peut pas porter —
//! un clip sans intervalle, deux clips au même instant de début, une
//! vitesse nulle — ne se décode toujours pas. L'intervalle d'un clip et
//! l'emprise d'un fondu viennent du domaine ([`Clip::timeline_range`],
//! [`Transition::footprint`](svarog_timeline::Transition::footprint)),
//! comme pour une page. Le rang d'historique que la ressource porte aussi
//! n'y sert qu'à la barre du projet (SV-349) : rien n'y est à comparer, la
//! lecture étant d'un tenant.
//!
//! **Les identifiants s'écrivent comme sur le fil des outils.** La forme du
//! fichier les porte en entiers ; la fenêtre les recopie dans ses requêtes
//! en chaîne décimale (ADR 0007), comme une page les lui aurait rendus. Le
//! domaine n'en expose pas la valeur, et serde seul la donne : un
//! identifiant se sérialise comme l'entier qu'il enveloppe
//! (`#[serde(transparent)]`), que serde sait écrire dans un
//! [`fmt::Formatter`].
//!
//! **Le catalogue nomme les clips**, ligne pour ligne celui de
//! `media_list`, sans aucun chemin.

use std::collections::HashMap;
use std::fmt::{self, Display, Write as _};

use serde::{Deserialize, Serialize};
use svarog_timeline::{
    Clip, Error, Marker, Stabilization, TextLayer, Timeline, Track, Unvalidated,
};

use super::facts::{Facts, Resolution};
use super::item::{Block, Ducking, Fade, ItemId, Lane, LinkId, Pin, Sound, TrackId};
use super::page::{MediaRow, Rank};
use super::row::Row;
use super::title::Title;
use super::{Scene, catalogue, label, names};

/// La ressource du projet ouvert, décodée : la scène qu'elle donne.
///
/// Une ressource lue est une scène valide : une timeline que la structure
/// ne porte pas, un élément dont le domaine ne calcule pas l'intervalle, ne
/// se décodent pas.
#[derive(Debug, Deserialize)]
#[serde(try_from = "Wire")]
pub(crate) struct Current(Scene);

impl From<Current> for Scene {
    fn from(current: Current) -> Self {
        current.0
    }
}

/// Ce que la scène lit de la ressource : la timeline, le catalogue, et le
/// rang d'historique, au même niveau qu'eux.
#[derive(Deserialize)]
struct Wire {
    timeline: Unvalidated,
    media: Vec<MediaRow>,
    #[serde(flatten)]
    rank: Rank,
}

impl TryFrom<Wire> for Current {
    type Error = Error;

    fn try_from(wire: Wire) -> Result<Self, Error> {
        let timeline = Timeline::try_from(wire.timeline)?;
        let settings = timeline.settings();
        let (width, height) = settings.resolution();
        let facts = Facts {
            duration: timeline.duration(),
            frame_rate: settings.frame_rate(),
            resolution: Resolution { width, height },
            media: catalogue(wire.media),
            history: wire.rank.history(),
            master: timeline.master(),
        };
        scene_of(&timeline, facts).map(Self)
    }
}

/// La scène que `timeline` donne sous `facts` : ses pistes, ses clips,
/// leurs médias nommés par le catalogue, ses marqueurs. C'est aussi celle
/// du contenu d'un bloc ouvert (SV-526, `inside.rs`).
pub(super) fn scene_of(timeline: &Timeline, facts: Facts) -> Result<Scene, Error> {
    let names = names(&facts.media);
    let lanes = timeline
        .tracks()
        .iter()
        .map(|track| lane(timeline, track, &names))
        .collect::<Result<_, _>>()?;
    let markers = timeline.markers().iter().map(pin).collect();
    Ok(Scene::of(facts, lanes, markers))
}

/// La rangée de `track`, une piste de `timeline`.
fn lane(
    timeline: &Timeline,
    track: &Track,
    names: &HashMap<String, String>,
) -> Result<Lane, Error> {
    let clips = track.clips().values();
    let clips = clips.map(|clip| block(timeline, clip, names));
    let layers = track.layers().map(layer_block);
    let fades = track.transitions().iter().map(|(at, fade)| {
        Ok(Fade {
            at: *at,
            kind: fade.kind.clone(),
            footprint: fade.footprint(*at)?,
        })
    });
    Ok(Lane {
        track_id: TrackId(decimal(track.id())),
        kind: track.kind(),
        name: track.name.clone(),
        muted: track.muted,
        locked: track.locked,
        volume: track.volume.percent(),
        solo: track.solo,
        pan: track.pan.value(),
        duck: track.duck.map(|duck| Ducking {
            under: TrackId(decimal(duck.under)),
            depth: duck.depth.value(),
        }),
        guide: track.guide,
        clips: Row::new(clips.collect::<Result<_, Error>>()?),
        layers: Row::new(layers.collect()),
        fades: Row::new(fades.collect::<Result<_, Error>>()?),
    })
}

/// Le pavé d'un calque : l'intervalle où il se voit, son texte et son
/// habillage.
fn layer_block(layer: &TextLayer) -> Block {
    Block {
        id: ItemId(decimal(layer.id)),
        span: layer.range,
        label: layer.content().to_owned(),
        link: None,
        source: None,
        speed: None,
        sound: None,
        media: None,
        transform: None,
        color: None,
        title: Some(Title::of(layer)),
        motion: None,
        video_effects: None,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: Stabilization::OFF,
        enabled: true,
    }
}

/// Le pavé d'un clip : l'intervalle qu'il occupe, le nom de son média, et
/// son groupe de liens, que la timeline tient et non le clip.
fn block(
    timeline: &Timeline,
    clip: &Clip,
    names: &HashMap<String, String>,
) -> Result<Block, Error> {
    Ok(Block {
        id: ItemId(decimal(clip.id)),
        span: clip.timeline_range()?,
        label: label(names, decimal(clip.media)),
        media: Some(decimal(clip.media)),
        link: timeline
            .link_of(clip.id)
            .map(|group| LinkId(decimal(group.id()))),
        source: Some(clip.source),
        speed: Some(clip.speed),
        sound: Some(Sound {
            volume: clip.volume.percent(),
            fade_in: clip.fade_in,
            fade_out: clip.fade_out,
            pan: clip.pan.value(),
            effects: clip.effects,
        }),
        transform: Some(clip.transform.clone()),
        color: Some(clip.color),
        title: None,
        motion: Some(clip.motion.clone()),
        video_effects: Some(clip.video_effects.clone()),
        reverse: clip.reverse,
        freeze: clip.freeze,
        extension_effects: clip.extension_effects.clone(),
        stabilization: clip.stabilization,
        enabled: clip.enabled,
    })
}

fn pin(marker: &Marker) -> Pin {
    Pin {
        id: ItemId(decimal(marker.id)),
        at: marker.at,
        label: marker.label.clone(),
        color: marker.color,
    }
}

/// `id` écrit comme le serveur l'écrit dans une réponse d'outil : l'entier
/// qu'il enveloppe, en décimal.
fn decimal(id: impl Serialize) -> String {
    let mut written = String::new();
    match write!(written, "{}", Decimal(id)) {
        Ok(()) => written,
        // Écrire un entier dans une chaîne n'échoue pas. S'il échouait, la
        // chaîne vide, qu'aucun outil ne lit comme un identifiant, ferait
        // refuser en `invalid_id` la requête qui la porte, comme le serveur
        // le fait d'un identifiant qui ne s'écrit pas (`text`,
        // `crates/mcp/src/error.rs`).
        Err(fmt::Error) => String::new(),
    }
}

/// Un identifiant que `Display` écrit par sa sérialisation.
struct Decimal<T>(T);

impl<T: Serialize> Display for Decimal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.serialize(f)
    }
}
