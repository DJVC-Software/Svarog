//! Ce que la description dresse par-dessus les clips : les fondus posés sur
//! les coupes, les calques texte, les marqueurs, les régions, les groupes de
//! liens.
//!
//! Tout ce qui est ici se résout sur l'état déjà bâti, jamais sur un rang
//! tiré à l'aveugle : un fondu ne se propose qu'aux coupes relues sur la
//! piste, sa durée est dérivée des deux voisins, et un groupe de liens
//! choisit ses membres parmi les clips que les pistes portent vraiment. Une
//! cible absente fait sauter la pose, elle ne rejette pas le cas.
//!
//! La borne de longueur d'un fondu est donc tenue par construction, et son
//! **dénominateur** aussi depuis SV-266 : [`plan_fades`] dit pourquoi, et
//! `limits.rs` chiffre le débordement que la trame a retiré du générateur.

use svarog_timeline::{
    Align, ClipId, Error, Marker, MarkerColor, Region, RegionKind, Rgba, TextLayer, TextStyle,
    TimeRange, Timecode, Timeline, Track, TrackId, Transition, TransitionKind,
};

use crate::assemble::{in_base, ticks};
use crate::draw::{self, Draw, LayerDraw, TEXTS};

/// Les couleurs de marqueur : toute l'énumération du domaine, indexée par le
/// rang **tiré**. Dérivée du rang du marqueur, comme elle l'était, elle
/// n'atteignait que trois teintes sur huit, et jamais les cinq autres.
const COLORS: [MarkerColor; draw::COLORS] = [
    MarkerColor::Red,
    MarkerColor::Orange,
    MarkerColor::Yellow,
    MarkerColor::Green,
    MarkerColor::Cyan,
    MarkerColor::Blue,
    MarkerColor::Purple,
    MarkerColor::White,
];

/// Les genres de région tirés par rang.
const KINDS: [RegionKind; 3] = [RegionKind::Review, RegionKind::Todo, RegionKind::Chapter];

/// Les genres de fondu, indexés par le rang tiré avec les huitièmes.
const FADES: [TransitionKind; 3] = [
    TransitionKind::CrossFade,
    TransitionKind::DipToBlack,
    TransitionKind::DipToWhite,
];

/// Un fondu retenu : l'instant de la coupe, la durée dérivée des deux
/// voisins, et le rang du genre tiré.
type Planned = (Timecode, Timecode, usize);

/// Le style des calques : fixe, la propriété ne porte pas sur lui. Les
/// couleurs et la police sont le même octet dans chaque cas, ce que le
/// ticket consigne comme écart.
pub(crate) fn style() -> TextStyle {
    TextStyle {
        font_family: "DejaVu Sans".to_owned(),
        size_px: 48,
        color: Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
        outline: None,
        background: None,
        align: Align::Center,
        finish: svarog_timeline::Finish::default(),
    }
}

/// Les fondus des coupes de la piste. La piste est relue pour ses coupes,
/// puis les poses sont jouées : le prêt mutable ne couvre pas la lecture.
pub(crate) fn dress_cuts(
    timeline: &mut Timeline,
    track: TrackId,
    fades: &[Option<(u32, usize)>],
) -> Result<(), Error> {
    let Some(handle) = timeline.track(track) else {
        return Ok(());
    };
    let planned = plan_fades(&spans(handle)?, fades)?;
    let Some(handle) = timeline.track_mut(track) else {
        return Ok(());
    };
    for (at, duration, kind) in planned {
        let kind = FADES[kind % FADES.len()].clone();
        handle.set_transition(at, Transition { kind, duration })?;
    }
    Ok(())
}

/// La position et la durée timeline de chaque clip de la piste, dans
/// l'ordre de l'index.
fn spans(handle: &Track) -> Result<Vec<(Timecode, Timecode)>, Error> {
    handle
        .clips()
        .values()
        .map(|clip| {
            clip.timeline_range()
                .map(|range| (clip.position, range.duration()))
        })
        .collect()
}

/// Un fondu par coupe vraie — le clip de gauche finit là où celui de droite
/// commence — dont la durée est une fraction de la plus courte des deux :
/// elle ne peut donc jamais excéder ce que `set_transition` accepte.
///
/// Son dénominateur ne déborde pas non plus, et c'est SV-266 qui le tient :
/// la position et la fin d'un clip sont sur la trame, sa durée timeline est
/// donc un nombre entier de trames, et son huitième s'écrit au plus sur
/// 240 000 — une trame de `30000/1001` i/s dure `1001/30000`. Avant la
/// trame, une durée timeline se comptait en ticks de source divisés par la
/// vitesse, et son huitième débordait `u32` (`limits.rs`) : ce générateur en
/// faisait son seul saut. Le débordement est désormais un échec dur, comme
/// tout autre refus.
fn plan_fades(
    spans: &[(Timecode, Timecode)],
    fades: &[Option<(u32, usize)>],
) -> Result<Vec<Planned>, Error> {
    let mut planned = Vec::new();
    for (rank, window) in spans.windows(2).enumerate() {
        let (left, right) = (window[0], window[1]);
        if left.0.checked_add(left.1)? != right.0 {
            continue;
        }
        let Some(Some((eighths, kind))) = fades.get(rank) else {
            continue;
        };
        let ratio = svarog_timeline::Ratio::new(i64::from(*eighths), 8)?;
        let duration = left.1.min(right.1).checked_mul_ratio(ratio)?;
        if duration.num() > 0 {
            planned.push((right.0, duration, *kind));
        }
    }
    Ok(planned)
}

/// Les calques d'une piste texte, pavés cumulativement comme les clips et,
/// comme eux, en trames : `Timeline::add_layer` refuse une borne hors trame.
pub(crate) fn lay_layers(
    timeline: &mut Timeline,
    track: TrackId,
    draws: &[LayerDraw],
    b: u32,
) -> Result<(), Error> {
    let rate = timeline.settings().frame_rate();
    let mut cursor = Timecode::new(0, 1)?;
    for spec in draws {
        let gap = Timecode::from_frames(i64::from(spec.gap), rate)?;
        let start = in_base(cursor.checked_add(gap)?, b)?;
        let len = in_base(Timecode::from_frames(i64::from(spec.len), rate)?, b)?;
        let range = TimeRange::new(start, len)?;
        cursor = range.end();
        let layer = TextLayer::new(
            timeline.fresh()?,
            range,
            TEXTS[spec.text % TEXTS.len()],
            style(),
        )?;
        timeline.add_layer(track, layer)?;
    }
    Ok(())
}

/// Les marqueurs et les régions, aux instants tirés. C'est ici que la
/// non-réduction survit le plus sûrement : `ticks` les porte dans la base et
/// aucune arithmétique ne suit, là où une position de clip repasse par une
/// addition qui réduit.
pub(crate) fn annotate(timeline: &mut Timeline, d: &Draw) -> Result<(), Error> {
    for spec in &d.markers {
        let marker = Marker {
            id: timeline.fresh()?,
            at: ticks(i64::from(spec.at), d.base)?,
            label: TEXTS[spec.label % TEXTS.len()].to_owned(),
            color: COLORS[spec.color % COLORS.len()],
            note: spec.note.map(|rank| TEXTS[rank % TEXTS.len()].to_owned()),
        };
        timeline.markers_mut().insert(marker)?;
    }
    for spec in &d.regions {
        let region = Region {
            id: timeline.fresh()?,
            range: TimeRange::new(
                ticks(i64::from(spec.start), d.base)?,
                ticks(i64::from(spec.len), d.base)?,
            )?,
            label: TEXTS[spec.label % TEXTS.len()].to_owned(),
            kind: KINDS[spec.kind % KINDS.len()],
        };
        timeline.regions_mut().insert(region)?;
    }
    Ok(())
}

/// Un groupe par description : un clip par piste, à partir d'un rang, en
/// sautant ceux qui sont déjà liés. Moins de deux membres libres, ou moins
/// de deux pistes porteuses : le groupe n'est pas créé — un saut, pas un
/// rejet, sinon une timeline sans clip rejetterait le cas entier.
pub(crate) fn link_groups(
    timeline: &mut Timeline,
    placed: &[(TrackId, Vec<ClipId>)],
    links: &[(usize, usize)],
) -> Result<(), Error> {
    let usable: Vec<&(TrackId, Vec<ClipId>)> =
        placed.iter().filter(|(_, ids)| !ids.is_empty()).collect();
    if usable.len() < 2 {
        return Ok(());
    }
    for (size, seed) in links {
        let members = free_members(timeline, &usable, (*size, *seed));
        if members.len() >= 2 {
            timeline.link(&members)?;
        }
    }
    Ok(())
}

/// Les membres d'un groupe : un clip encore libre par piste, à partir du
/// rang `seed`, jusqu'à `size`.
fn free_members(
    timeline: &Timeline,
    usable: &[&(TrackId, Vec<ClipId>)],
    (size, seed): (usize, usize),
) -> Vec<ClipId> {
    let mut members = Vec::new();
    for offset in 0..usable.len() {
        if members.len() == size {
            break;
        }
        let (_, ids) = usable[(seed + offset) % usable.len()];
        let free = ids
            .iter()
            .find(|id| timeline.link_of(**id).is_none())
            .copied();
        if let Some(id) = free {
            members.push(id);
        }
    }
    members
}
