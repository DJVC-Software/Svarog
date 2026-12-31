//! La zone sûre (SV-439, SV-477, SV-478) : les titres et les sous-titres
//! que l'interface du réseau recouvre, ou qui couvrent une zone à éviter,
//! chacun avec une place conseillée ; et, sans réseau, les alertes du
//! contrôle pour les textes posés sur le sujet.

use crate::mix_check::{Alert, Defect};
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::text_layer::TextLayer;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::{Track, TrackKind};

use super::network::Margins;
use super::zone::{self, Avoid, Spot, SubtitleBand};
use super::{Brief, Tip, Topic, Verdict, tip};

/// Les titres et les sous-titres à déplacer, et où.
pub(super) fn safe_zone(timeline: &Timeline, brief: &Brief<'_>) -> Tip {
    let margins = brief.network.margins();
    let mut found = tip(
        Topic::SafeZone,
        Verdict::Good,
        String::new(),
        Timecode::ZERO,
    );
    let mut first: Option<Timecode> = None;
    for layer in titles(timeline) {
        if let Some(spot) = moved(timeline, layer, brief.avoid, margins.as_ref()) {
            found.spots.push(spot);
            found.layers.push(layer.id);
            let start = layer.range.start();
            first = Some(first.map_or(start, |at| at.min(start)));
        }
    }
    if let Some(band) = brief.subtitles {
        let frame = timeline.settings().resolution();
        if let Some(spot) = raised(band, frame, brief.avoid, margins.as_ref()) {
            found.spots.push(spot);
            first.get_or_insert(Timecode::ZERO);
        }
    }
    let name = brief.network.name();
    let Some(at) = first else {
        found.note = format!(
            "Aucun texte sous l'interface de {name} ni sur une zone à éviter (zones approchées)"
        );
        return found;
    };
    found.verdict = Verdict::Review;
    found.at = at;
    found.note = format!(
        "{} texte(s) sous l'interface de {name} ou sur une zone à éviter : `suggested` donne une \
         place libre (zones approchées)",
        found.spots.len()
    );
    found
}

/// La place conseillée du point d'ancrage de `layer`, s'il est à
/// déplacer.
fn moved(
    timeline: &Timeline,
    layer: &TextLayer,
    avoid: &[Avoid],
    margins: Option<&Margins>,
) -> Option<Spot> {
    let zones = zone::active(timeline, avoid, layer.range);
    let block = zone::block(layer, timeline.settings().resolution());
    if !zone::covers(&block, margins, &zones) {
        return None;
    }
    let (x, y) = zone::suggest(block, margins, &zones);
    let percent = |ratio: Ratio| ratio.num() * 100 / i64::from(ratio.den().get());
    let (px, py) = layer.position();
    Some(Spot {
        layer: Some(layer.id),
        x: percent(px) + x - block.x,
        y: percent(py) + y - block.y,
    })
}

/// La place conseillée du bas des sous-titres de `band`, s'ils sont à
/// déplacer ; toutes les zones comptent, les répliques couvrant la vidéo.
fn raised(
    band: SubtitleBand,
    frame: (u32, u32),
    avoid: &[Avoid],
    margins: Option<&Margins>,
) -> Option<Spot> {
    // Le cadre d'un sujet qui bouge se suit réplique par réplique
    // (`lift.rs`) : la bande entière n'évite que les zones fixes.
    let zones: Vec<_> = avoid
        .iter()
        .filter(|avoid| avoid.during.is_none())
        .map(|avoid| avoid.area)
        .collect();
    let block = zone::subtitle_block(band, frame);
    if !zone::covers(&block, margins, &zones) {
        return None;
    }
    let (_, y) = zone::suggest(block, margins, &zones);
    Some(Spot {
        layer: None,
        x: 50,
        y: y + block.h,
    })
}

/// La place conseillée de chaque titre qui couvre une zone de `avoid`,
/// sans réseau visé (SV-486) : ce que `fix` pose quand seules les zones
/// comptent.
#[must_use]
pub fn title_spots(timeline: &Timeline, avoid: &[Avoid]) -> Vec<Spot> {
    titles(timeline)
        .filter_map(|layer| moved(timeline, layer, avoid, None))
        .collect()
}

/// Les titres de la timeline.
fn titles(timeline: &Timeline) -> impl Iterator<Item = &TextLayer> {
    timeline
        .tracks()
        .iter()
        .filter(|track| track.kind() == TrackKind::Text)
        .flat_map(Track::layers)
}

/// Une alerte `text_over_subject` par titre qui couvre une zone de
/// `avoid`, le temps où elle compte, et `subtitles_over_subject` si la
/// bande des sous-titres incrustés `subtitles` en couvre une ; par début.
#[must_use]
pub fn subject_alerts(
    timeline: &Timeline,
    avoid: &[Avoid],
    subtitles: Option<SubtitleBand>,
) -> Vec<Alert> {
    let mut alerts: Vec<Alert> = subtitles
        .and_then(|band| subtitle_alert(timeline, avoid, band))
        .into_iter()
        .collect();
    let text = timeline
        .tracks()
        .iter()
        .filter(|track| track.kind() == TrackKind::Text);
    for track in text {
        alerts.extend(
            track
                .layers()
                .filter_map(|layer| title_alert(timeline, avoid, (track, layer))),
        );
    }
    alerts.sort_by_key(|alert| (alert.range.start(), alert.range.end()));
    alerts
}

/// L'alerte de `layer`, posé sur `track`, s'il couvre une zone active.
fn title_alert(
    timeline: &Timeline,
    avoid: &[Avoid],
    (track, layer): (&Track, &TextLayer),
) -> Option<Alert> {
    let block = zone::block(layer, timeline.settings().resolution());
    let touched: Vec<&Avoid> = avoid
        .iter()
        .filter(|avoid| {
            zone::active(timeline, std::slice::from_ref(*avoid), layer.range)
                .iter()
                .any(|area| block.overlaps(area))
        })
        .collect();
    (!touched.is_empty()).then(|| Alert {
        defect: Defect::TextOverSubject { layer: layer.id },
        range: layer.range,
        tracks: vec![track.id()],
        clips: touched.iter().filter_map(|avoid| avoid.clip).collect(),
    })
}

/// L'alerte des sous-titres de `band`, sur toute la vidéo, s'ils couvrent
/// une zone.
fn subtitle_alert(timeline: &Timeline, avoid: &[Avoid], band: SubtitleBand) -> Option<Alert> {
    let block = zone::subtitle_block(band, timeline.settings().resolution());
    let touched: Vec<&Avoid> = avoid
        .iter()
        .filter(|avoid| avoid.during.is_none() && block.overlaps(&avoid.area))
        .collect();
    let range = TimeRange::new(Timecode::ZERO, timeline.duration()).ok()?;
    (!touched.is_empty()).then(|| Alert {
        defect: Defect::SubtitlesOverSubject,
        range,
        tracks: Vec::new(),
        clips: touched.iter().filter_map(|avoid| avoid.clip).collect(),
    })
}
