//! La description jouée par les écritures publiques du domaine : pistes,
//! médias, clips. Ce que la description dresse ensuite — fondus, calques,
//! annotations, liens — est dans `dress.rs`.
//!
//! Le pavage est cumulatif : la position d'un clip est la fin du précédent
//! plus son écart, donc deux clips ne partagent jamais un instant sans
//! qu'aucune position absolue ne soit tirée, et `check_invariants` n'a
//! jamais à refuser un chevauchement.
//!
//! Chaque instant est porté dans la base de temps de la timeline par
//! [`ticks`], c'est-à-dire `Timecode::new` puis `rescale` : c'est la seule
//! fabrique du domaine qui rende une fraction non réduite, et c'est l'axe
//! sur lequel le point fixe du texte peut tomber. Ce que ce `rescale` achète
//! est compté par `coverage.rs`, sur son échelle et sous son plancher.
//!
//! **Ce que sa disparition coûte est mesuré dans ce dépôt**, en retirant le
//! `rescale` d'ici et en rejouant `coverage.rs` : privé des deux — celui de
//! [`ticks`] et celui d'[`in_base`], les deux producteurs de l'axe — le
//! générateur porte **0 fraction non réduite sur 1 000 cas**, et **15 des 16
//! épreuves restent vertes**, seul le plancher de la couverture tombant. Privé
//! du seul `rescale` de [`ticks`], il en porte encore 553, sous le plancher de
//! 600 tout de même. Aucun banc hors dépôt n'est invoqué : un chiffre que ce
//! dépôt ne peut pas rejouer ne vaudrait rien ici.
//!
//! La raison est celle que `limits::an_unreduced_base_does_not_survive_an_addition`
//! montre sur l'addition de zéro : toute arithmétique de `Timecode` passe par
//! `fit`, qui divise par le PGCD, donc une valeur n'est non réduite que si elle
//! est `rescale`ée et stockée sans arithmétique ensuite.

use std::num::NonZeroU32;

use svarog_project::{Project, ProjectMeta};
use svarog_timeline::{
    Clip, ClipId, Error, FrameRate, MediaRef, Ratio, TimeRange, Timecode, Timeline,
    TimelineSettings, TrackId, TrackKind, Volume,
};

use crate::draw::{self, ClipDraw, Draw, SPEEDS, TEXTS, TrackDraw};
use crate::dress;

/// Les types de piste porteuse de clips ; le texte est réservé aux calques.
const KINDS: [TrackKind; 3] = [TrackKind::Video, TrackKind::Audio, TrackKind::Subtitle];

/// Les cadences tirées : deux entières et deux à dénominateur 1 001, la
/// famille que `FrameRate` porte pour le NTSC. Sans ce tirage,
/// `oracle::shape` comparait `25/1` à `25/1` dans chacun des 1 000 cas.
pub(crate) const RATES: [FrameRate; draw::RATES] = [
    FrameRate::FPS_25,
    FrameRate::FPS_24,
    FrameRate::FPS_29_97,
    FrameRate::FPS_23_976,
];

/// Les résolutions tirées : 16/9 en deux tailles et une 4/3, pour que le
/// couple écrit ne soit pas le même octet partout.
pub(crate) const RESOLUTIONS: [(u32, u32); draw::RESOLUTIONS] =
    [(1_920, 1_080), (1_280, 720), (720, 576)];

/// Ce qu'un cas assemblé rend : le projet, et ce que la couverture lit sur
/// l'état bâti plutôt que sur le texte.
pub(crate) struct Built {
    /// Le projet, à la version de schéma courante.
    pub(crate) project: Project,
    /// Combien de pistes portent au moins un clip : ce que le texte ne dit
    /// pas d'une ligne, et ce que le plancher « ≥ 2 pistes » compte.
    pub(crate) tracks_with_clips: usize,
}

/// Ce que les clips d'une piste ont besoin de savoir : la base de temps, la
/// cadence et les médias que la description a déclarés.
struct Stock<'a> {
    base: u32,
    rate: FrameRate,
    media: &'a [MediaRef],
}

/// La base de temps en `NonZeroU32` ; `0` n'est pas tirable, mais le type
/// l'exige et le refus doit rester typé plutôt que forcé.
pub(crate) fn base(den: u32) -> Result<NonZeroU32, Error> {
    NonZeroU32::new(den).ok_or(Error::ZeroDenominator)
}

/// `n / b`, porté dans la base `b` sans réduction quand c'est exact, la
/// valeur réduite sinon. Le repli est compté par `coverage.rs`, jamais
/// supposé : c'est lui qui dirait qu'un `rescale` a cessé de mordre.
pub(crate) fn ticks(n: i64, b: u32) -> Result<Timecode, Error> {
    let value = Timecode::new(n, b)?;
    Ok(value.rescale(base(b)?).unwrap_or(value))
}

/// La même bascule sur une valeur que le domaine vient de calculer : une
/// addition l'a réduite, et la stocker non réduite est tout l'intérêt.
pub(crate) fn in_base(value: Timecode, b: u32) -> Result<Timecode, Error> {
    Ok(value.rescale(base(b)?).unwrap_or(value))
}

/// La description jouée. Tout refus du domaine est une erreur, donc un
/// échec dur : aucun cas ne saute — le seul saut qu'ait connu ce
/// générateur, un fondu dont la durée débordait, n'a plus de cas depuis
/// SV-266 (`dress::plan_fades`).
pub(crate) fn assemble(d: &Draw) -> Result<Built, Error> {
    let rate = RATES[d.rate % RATES.len()];
    let settings = TimelineSettings::new(
        base(d.base)?,
        rate,
        RESOLUTIONS[d.resolution % RESOLUTIONS.len()],
    )?;
    let mut timeline = Timeline::new(settings);
    let media = library(&mut timeline, d)?;
    let stock = Stock {
        base: d.base,
        rate,
        media: &media,
    };
    let mut placed = Vec::new();
    for spec in &d.tracks {
        placed.push(lay(&mut timeline, spec, &stock)?);
    }
    dress::annotate(&mut timeline, d)?;
    dress::link_groups(&mut timeline, &placed, &d.links)?;
    let tracks_with_clips = placed.iter().filter(|(_, ids)| !ids.is_empty()).count();
    Ok(Built {
        project: Project::new(meta(), timeline),
        tracks_with_clips,
    })
}

/// Les dates et le nom sont fixes : aucune horloge n'est lue ici, et le nom
/// porte un anti-slash et un guillemet droit — les deux seuls caractères que
/// serde échappe ici — pour que l'échappement JSON des métadonnées soit sur
/// le chemin de chaque cas. Les guillemets français et l'accent, eux, sortent
/// en UTF-8 brut : ils n'achètent pas d'échappement, seulement du non-ASCII.
fn meta() -> ProjectMeta {
    ProjectMeta {
        name: "Projet « é » \\ \"cas\"".to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_001,
        app_version: "0.0.0".to_owned(),
    }
}

/// Les médias déclarés, chacun avec un identifiant du générateur de la
/// timeline : c'est lui que `validate` compare à ce que l'état porte.
fn library(timeline: &mut Timeline, d: &Draw) -> Result<Vec<MediaRef>, Error> {
    let mut media = Vec::new();
    for &len in &d.media {
        let id = timeline.fresh()?;
        media.push(MediaRef {
            id,
            duration: Timecode::new(i64::from(len), d.base)?,
            has_video: true,
            audio_channels: 2,
            frame_rate: Some(FrameRate::FPS_25),
        });
    }
    Ok(media)
}

/// Une piste posée, et les clips qu'elle porte.
fn lay(
    timeline: &mut Timeline,
    spec: &TrackDraw,
    stock: &Stock,
) -> Result<(TrackId, Vec<ClipId>), Error> {
    match spec {
        TrackDraw::Media {
            kind,
            name,
            muted,
            locked,
            volume,
            clips,
            fades,
        } => {
            let track = timeline.add_track(KINDS[kind % KINDS.len()], TEXTS[name % TEXTS.len()])?;
            let ids = lay_clips(timeline, track, clips, stock)?;
            // Les fondus d'abord, le verrou ensuite : une piste verrouillée
            // refuse le montage, et c'est l'état écrit qu'on veut varier.
            dress::dress_cuts(timeline, track, fades)?;
            if let Some(handle) = timeline.track_mut(track) {
                handle.muted = *muted;
                handle.locked = *locked;
                handle.volume = Volume::new(*volume).unwrap_or_default();
            }
            Ok((track, ids))
        }
        TrackDraw::Text { name, layers } => {
            let track = timeline.add_track(TrackKind::Text, TEXTS[name % TEXTS.len()])?;
            dress::lay_layers(timeline, track, layers, stock.base)?;
            Ok((track, Vec::new()))
        }
    }
}

fn lay_clips(
    timeline: &mut Timeline,
    track: TrackId,
    draws: &[ClipDraw],
    stock: &Stock,
) -> Result<Vec<ClipId>, Error> {
    let mut cursor = Timecode::new(0, 1)?;
    let mut ids = Vec::new();
    for spec in draws {
        let media = &stock.media[spec.media % stock.media.len()];
        let (num, den) = SPEEDS[spec.speed % SPEEDS.len()];
        let speed = Ratio::new(num, den)?;
        let source = source_of(spec, media, speed, stock)?;
        let gap = Timecode::from_frames(i64::from(spec.gap), stock.rate)?;
        let position = in_base(cursor.checked_add(gap)?, stock.base)?;
        let mut clip = Clip::new(timeline.fresh()?, media, source, position)?;
        clip.speed = speed;
        clip.enabled = spec.enabled;
        cursor = clip.timeline_range()?.end();
        ids.push(clip.id);
        timeline.add_clip(track, clip)?;
    }
    Ok(ids)
}

/// La portion de source prise dans le média. Sa fin sur la timeline — la
/// position plus la source divisée par la vitesse — doit tomber sur la
/// trame (SV-266), donc la source dure un nombre entier de trames fois la
/// vitesse : en millièmes de celles que la source restante fournit, jamais
/// moins d'une. Le début est en millièmes de la durée du média ; s'il ne
/// reste pas une trame après lui, la source repart du début du média, qui
/// en fournit toujours une (`draw::draw`). Rien ne peut donc sortir du
/// média, et `Error::SourceExhausted` n'est pas un refus à sauter.
fn source_of(
    spec: &ClipDraw,
    media: &MediaRef,
    speed: Ratio,
    stock: &Stock,
) -> Result<TimeRange, Error> {
    let b = stock.base;
    let total = media.duration.rescale(base(b)?)?.num();
    let mut start = (i64::from(spec.start_permille) * total / 1_000).min(total - 1);
    let mut room = fitting(ticks(total - start, b)?, speed, stock.rate)?;
    if room == 0 {
        start = 0;
        room = fitting(media.duration, speed, stock.rate)?;
    }
    let frames = (i64::from(spec.len_permille) * room / 1_000).max(1);
    let len = Timecode::from_frames(frames, stock.rate)?.checked_mul_ratio(speed)?;
    TimeRange::new(ticks(start, b)?, in_base(len, b)?)
}

/// Combien de trames entières `source` dure sur la timeline à `speed`.
fn fitting(source: Timecode, speed: Ratio, rate: FrameRate) -> Result<i64, Error> {
    source.checked_div(speed)?.frame_containing(rate)
}
