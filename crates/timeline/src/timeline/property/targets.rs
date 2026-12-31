//! Ce qu'une opération tirée au sort vise, nommé par rang du moment :
//! une piste, un clip sur elle, une autre piste, un clip lié, une coupe,
//! un instant dans un clip. Une séquence en ajoute et en retire, et un
//! rang désigne toujours quelque chose tant qu'il en reste un ; rien
//! trouvé, l'opération ne joue pas.

use crate::clip::Clip;
use crate::editor::Editor;
use crate::error::Error;
use crate::frame_rate::FrameRate;
use crate::ids::{ClipId, TrackId};
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::timeline::property::draws::Pick;
use crate::track::{Track, TrackKind};

/// La piste de rang `rank` parmi celles que `keep` retient.
pub(super) fn track_at(
    editor: &Editor,
    rank: usize,
    keep: impl Fn(&Track) -> bool,
) -> Option<TrackId> {
    let tracks: Vec<TrackId> = editor
        .timeline()
        .tracks()
        .iter()
        .filter(|track| keep(track))
        .map(Track::id)
        .collect();
    tracks.get(rank % tracks.len().max(1)).copied()
}

/// Une piste qui joue un média : c'est là que les clips se posent.
pub(super) fn plays_media(track: &Track) -> bool {
    matches!(track.kind(), TrackKind::Video | TrackKind::Audio)
}

pub(super) fn is_text(track: &Track) -> bool {
    track.kind() == TrackKind::Text
}

/// Le clip de rang `rank` sur la piste `track`, s'il y en a un.
pub(super) fn clip_on(editor: &Editor, track: TrackId, rank: usize) -> Option<Clip> {
    let clips = editor.timeline().track(track)?.clips();
    clips.values().nth(rank % clips.len().max(1)).cloned()
}

/// Le clip que `pick` désigne et sa piste, s'il y en a un.
pub(super) fn picked(editor: &Editor, pick: Pick) -> Option<(TrackId, Clip)> {
    let track = track_at(editor, pick.0, |_| true)?;
    Some((track, clip_on(editor, track, pick.1)?))
}

/// La piste d'un autre rang que celui de `pick`, par `offset` parmi les
/// autres. Deux à quatre pistes, aucune ne part : il y en a toujours une.
pub(super) fn other_track(editor: &Editor, pick: Pick, offset: usize) -> Option<TrackId> {
    let count = editor.timeline().tracks().len();
    let rank = (pick.0 % count + 1 + offset % (count - 1).max(1)) % count;
    track_at(editor, rank, |_| true)
}

/// Le clip lié de rang `nth`, par groupe puis par membre.
pub(super) fn linked_nth(editor: &Editor, nth: usize) -> Option<ClipId> {
    let linked: Vec<ClipId> = editor
        .timeline()
        .link_groups()
        .flat_map(|group| group.members().iter().copied())
        .collect();
    linked.get(nth % linked.len().max(1)).copied()
}

/// La coupe de rang `nth` de la piste de rang `rank` : la fin d'un clip
/// où le suivant commence.
pub(super) fn cut_nth(
    editor: &Editor,
    rank: usize,
    nth: usize,
) -> Result<Option<(TrackId, Timecode)>, Error> {
    let Some(track) = track_at(editor, rank, |_| true) else {
        return Ok(None);
    };
    let Some(placed) = editor.timeline().track(track) else {
        return Ok(None);
    };
    let mut cuts = Vec::new();
    let mut end = None;
    for clip in placed.clips().values() {
        let range = clip.timeline_range()?;
        if end == Some(range.start()) {
            cuts.push(range.start());
        }
        end = Some(range.end());
    }
    Ok(cuts.get(nth % cuts.len().max(1)).map(|&cut| (track, cut)))
}

/// L'instant à `eighths` huitièmes de `range`, sur la trame qui le
/// contient : dans le clip dès qu'il fait quelques trames, sur une borne —
/// refusé — pour un plus court.
///
/// La trame et non le tick : scinder écrit deux clips, et leurs bornes
/// doivent tomber sur la grille (SV-266).
pub(super) fn inside(range: TimeRange, eighths: i64, rate: FrameRate) -> Result<Timecode, Error> {
    let offset = range
        .duration()
        .checked_mul(eighths)?
        .checked_div(Ratio::new(8, 1)?)?;
    let frames = offset.frame_containing(rate)?;
    range
        .start()
        .checked_add(Timecode::from_frames(frames, rate)?)
}
