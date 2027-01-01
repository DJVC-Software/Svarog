//! Chaque étiquette est celle de l'opération qui la pose, et les
//! trente-trois y passent.
//!
//! L'étiquette n'est portée ni par la commande ni par son inverse : elle
//! est écrite au **site d'appel**, en argument de [`History::execute`].
//! Rien dans le type ne lie donc `EditKind::Insert` à `Editor::insert` —
//! échanger deux étiquettes entre deux sites compile, ne change aucune
//! forme de timeline, et laisse vertes les épreuves qui comparent des
//! ensembles de noms ; l'agent lirait dans `undone` une opération qu'il n'a
//! pas écrite. D'où ces épreuves, les seules à lier un site à son
//! étiquette : un `match` sans joker, pour qu'une variante neuve ne compile
//! pas sans la sienne, et une liste dont `kinds::rank` garde qu'elle les
//! porte toutes.

use crate::catalog::MediaCatalog;
use crate::clip::{ClipSound, ColorGrade, Transform};
use crate::editor::tests::{editor, fade, layer, marker, media, region, seconds, seconds_at, span};
use crate::ids::{ClipId, MarkerId, MediaId, RegionId, TrackId};
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::text_layer::TextLayer;
use crate::timecode::Timecode;
use crate::timeline::{Insertion, Move, Trim, TrimMode};
use crate::track::TrackKind;
use crate::trim::Edge;
use crate::volume::Volume;

use self::kinds::ALL;
use self::tracks::mix;
use super::*;

mod kinds;
mod nesting;
mod tracks;

/// Un montage où les trente-trois opérations ont de quoi s'appliquer : une
/// piste vidéo de trois clips bout à bout d'un même média de huit
/// secondes — `[0, 2)`, `[2, 4)`, `[4, 6)` — avec un fondu sur la première
/// coupe, un clip sonore libre, un autre lié au dernier clip vidéo sur une
/// piste à lui, une piste de titres et son calque, une piste vide à
/// retirer, un marqueur et une région.
struct Stage {
    editor: Editor,
    video: TrackId,
    text: TrackId,
    spare: TrackId,
    /// `[0, 2)`, `[2, 4)`, `[4, 6)` sur la piste vidéo ; le dernier est lié.
    row: [ClipId; 3],
    /// Le clip sonore que rien ne lie.
    sound: ClipId,
    /// Le calque de la piste de titres.
    title: TextLayer,
    catalog: MediaCatalog,
    marker: MarkerId,
    region: RegionId,
    /// Un bloc imbriqué, seul sur sa piste, et son contenu (SV-525).
    block: (ClipId, crate::Nest),
}

/// Un clip de deux secondes de `source`, posé à `at` secondes sur `track`,
/// source à l'avenant.
fn placed_at(
    editor: &mut Editor,
    track: TrackId,
    source: MediaId,
    at: i64,
) -> Result<ClipId, Error> {
    let mut clip = seconds_at(editor, at, 2)?;
    clip.media = source;
    clip.source = TimeRange::new(seconds(at)?, seconds(2)?)?;
    editor.add_clip(track, clip.clone())?;
    Ok(clip.id)
}

/// La piste de titres et son calque, un marqueur et une région.
fn decorated(editor: &mut Editor) -> Result<(TrackId, TextLayer, MarkerId, RegionId), Error> {
    let text = editor.add_track(TrackKind::Text, "T")?;
    let over = layer(editor, seconds(1)?, seconds(1)?)?;
    editor.add_layer(text, over.clone())?;
    let pin = marker(editor, seconds(1)?)?;
    let marked = pin.id;
    editor.add_marker(pin)?;
    let chapter = region(editor, seconds(0)?, seconds(2)?)?;
    let charted = chapter.id;
    editor.add_region(chapter)?;
    Ok((text, over, marked, charted))
}

fn staged() -> Result<Stage, Error> {
    let mut editor = editor()?;
    let source: MediaId = editor.fresh()?;
    let video = editor.add_track(TrackKind::Video, "V")?;
    let row = [
        placed_at(&mut editor, video, source, 0)?,
        placed_at(&mut editor, video, source, 2)?,
        placed_at(&mut editor, video, source, 4)?,
    ];
    editor.set_transition(video, seconds(2)?, fade(1, 2)?)?;
    let audio = editor.add_track(TrackKind::Audio, "A")?;
    let sound = placed_at(&mut editor, audio, source, 0)?;
    let other = editor.add_track(TrackKind::Audio, "A2")?;
    let mate = placed_at(&mut editor, other, source, 4)?;
    editor.link(&[row[2], mate])?;
    let (text, title, marker, region) = decorated(&mut editor)?;
    let spare = editor.add_track(TrackKind::Audio, "A3")?;
    let block = nesting::block(&mut editor)?;
    Ok(Stage {
        editor,
        video,
        text,
        spare,
        row,
        sound,
        title,
        catalog: [media(source, 8)?].into_iter().collect(),
        marker,
        region,
        block,
    })
}

/// Un calque de plus sur `track`, hors de celui que le montage porte déjà.
fn add_layer(editor: &mut Editor, track: TrackId) -> Result<(), Error> {
    let over = layer(editor, seconds(3)?, seconds(1)?)?;
    editor.add_layer(track, over)
}

/// Le calque du montage sous un autre texte : une modification qui écrit.
fn retitled(title: &TextLayer) -> Result<TextLayer, Error> {
    let mut retitled = title.clone();
    retitled.set_content("Titre revu")?;
    Ok(retitled)
}

/// Un clip de plus sur `track`, après les trois du montage.
fn add_clip(editor: &mut Editor, track: TrackId) -> Result<(), Error> {
    let clip = seconds_at(editor, 8, 2)?;
    editor.add_clip(track, clip)
}

/// Une insertion d'une seconde en une seconde, qui scinde le premier clip.
fn insert(editor: &mut Editor, track: TrackId) -> Result<(), Error> {
    let clip = seconds_at(editor, 9, 1)?;
    let insertion = Insertion {
        track,
        at: seconds(1)?,
        ripple_all_tracks: false,
    };
    editor.insert(clip, insertion).map(drop)
}

/// Un écrasement de la première seconde de `track`.
fn overwrite(editor: &mut Editor, track: TrackId) -> Result<(), Error> {
    let clip = seconds_at(editor, 0, 1)?;
    editor.overwrite(track, seconds(0)?, clip).map(drop)
}

fn add_marker(editor: &mut Editor) -> Result<(), Error> {
    let pin = marker(editor, seconds(3)?)?;
    editor.add_marker(pin)
}

fn add_region(editor: &mut Editor) -> Result<(), Error> {
    let chapter = region(editor, seconds(4)?, seconds(2)?)?;
    editor.add_region(chapter)
}

/// Une demi-seconde rognée au point d'entrée, sans ripple.
fn trim() -> Result<Trim, Error> {
    Ok(Trim {
        edge: Edge::In,
        delta: Timecode::new(2, 5)?,
        mode: TrimMode::Plain,
    })
}

/// La place libre où déplacer un clip, loin des trois du montage.
fn elsewhere(track: TrackId) -> Result<Move, Error> {
    Ok(Move {
        track,
        at: seconds(9)?,
    })
}

impl Stage {
    /// Joue l'opération que `kind` nomme, et une seule. Le `match` n'a pas
    /// de joker : une variante neuve ne compile pas sans l'opération qui la
    /// pose. Les retraits sont assertés plutôt que laissés muets — un `None`
    /// n'écrirait rien, et l'épreuve accuserait l'étiquette d'un montage mal
    /// bâti.
    #[expect(
        clippy::too_many_lines,
        reason = "une table, une branche par variante : la découper rendrait le joker qu'elle refuse"
    )]
    fn play(&mut self, kind: EditKind) -> Result<(), Error> {
        let (video, text, spare, cut) = (self.video, self.text, self.spare, seconds(2)?);
        let ([first, middle, last], sound, editor) = (self.row, self.sound, &mut self.editor);
        match kind {
            EditKind::AddTrack => editor.add_track(TrackKind::Video, "V2").map(drop)?,
            EditKind::RemoveTrack => assert!(editor.remove_track(spare).is_some(), "piste"),
            EditKind::RenameTrack => editor.rename_track(video, "Caméra A")?,
            EditKind::SetLocked => editor.set_locked(video, true)?,
            EditKind::SetMuted | EditKind::SetSolo | EditKind::SetPan | EditKind::SetDuck => {
                mix(editor, kind, video)?;
            }
            EditKind::SetSynthetic => mix(editor, kind, video)?,
            EditKind::SetGuide => editor.set_guide(spare, true)?,
            EditKind::SetVolume | EditKind::SetSound => lower(editor, kind, video, sound)?,
            EditKind::SetTransition => editor.set_transition(video, cut, fade(1, 4)?).map(drop)?,
            EditKind::RemoveTransition => assert!(editor.remove_transition(video, cut).is_some()),
            EditKind::AddLayer => add_layer(editor, text)?,
            EditKind::UpdateLayer => editor.update_layer(retitled(&self.title)?)?,
            EditKind::RemoveLayer => assert!(editor.remove_layer(self.title.id).is_some()),
            EditKind::AddClip => add_clip(editor, video)?,
            EditKind::RemoveClip => assert!(editor.remove_clip(sound).is_some(), "clip"),
            EditKind::Link => editor.link(&[first, sound]).map(drop)?,
            EditKind::Unlink => editor.unlink(last)?,
            EditKind::SetEnabled => editor.set_enabled(sound, false)?,
            EditKind::SetSpeed | EditKind::Batch => faster(editor, kind, sound)?,
            EditKind::SetTransform | EditKind::SetColor | EditKind::SetMotion => {
                look(editor, kind, sound)?;
            }
            EditKind::SetReverse => editor.set_reverse(sound, true)?,
            EditKind::SetVideoEffects => editor.set_video_effects(sound, looked())?,
            EditKind::SetExtensionEffects => editor.set_extension_effects(sound, added())?,
            EditKind::SetStabilization => editor.set_stabilization(sound, steadied())?,
            EditKind::Annex => editor.annex("avant".into(), "après".into()),
            EditKind::SetRamp => editor.ramp(middle, crate::SpeedRamp::Rising).map(drop)?,
            EditKind::Insert => insert(editor, video)?,
            EditKind::Overwrite => overwrite(editor, video)?,
            EditKind::Split => editor.split(video, seconds(1)?).map(drop)?,
            EditKind::Trim => editor.trim(middle, trim()?, &self.catalog)?,
            EditKind::RippleDelete => editor.ripple_delete(video, middle).map(drop)?,
            EditKind::Lift => editor.lift(video, span(0, 1)?)?,
            EditKind::Extract => editor.extract(span(0, 1)?)?,
            EditKind::MoveClip => editor.move_clip(middle, elsewhere(video)?, &self.catalog)?,
            EditKind::Slip => editor.slip(middle, seconds(1)?, &self.catalog)?,
            EditKind::Slide => editor.slide(middle, seconds(1)?, &self.catalog)?,
            EditKind::AddMarker => add_marker(editor)?,
            EditKind::RemoveMarker => assert!(editor.remove_marker(self.marker).is_some()),
            EditKind::AddRegion => add_region(editor)?,
            EditKind::RemoveRegion => assert!(editor.remove_region(self.region).is_some()),
            EditKind::SplitAll => editor.split_all(&[video, spare], seconds(1)?).map(drop)?,
            EditKind::RippleDeleteClips => editor.ripple_delete_clips(&[middle, sound])?,
            EditKind::LiftClips => editor.lift_clips(&[middle, sound])?,
            EditKind::Nest => nesting::nest(editor, self.block.0).map(drop)?,
            EditKind::Unnest => editor.unnest(self.block.0, &self.block.1).map(drop)?,
            EditKind::SetMaster => {
                let master =
                    crate::Master::new(Some(-140), None).unwrap_or_else(|_| unreachable!());
                editor.set_master(master)?;
            }
        }
        Ok(())
    }
}

/// Double la vitesse du clip `sound`, seule ou dans un lot qui le désactive
/// aussi, selon `kind`.
fn faster(editor: &mut Editor, kind: EditKind, sound: ClipId) -> TestResult {
    if kind == EditKind::SetSpeed {
        return editor.set_speed(sound, Ratio::new(2, 1)?);
    }
    let off = |editor: &mut Editor| editor.set_enabled(sound, false);
    let faster = |editor: &mut Editor| editor.set_speed(sound, Ratio::new(2, 1)?);
    let edits: [&dyn Fn(&mut Editor) -> TestResult; 2] = [&off, &faster];
    editor
        .batch(edits)
        .map(drop)
        .map_err(|refusal| refusal.source)
}

/// Baisse le son de la piste `video` ou du clip `sound`, selon `kind`.
fn lower(editor: &mut Editor, kind: EditKind, video: TrackId, sound: ClipId) -> TestResult {
    let half = Volume::new(50).unwrap_or_default();
    if kind == EditKind::SetVolume {
        return editor.set_volume(video, half);
    }
    editor.set_sound(sound, ClipSound::Volume(half))
}

/// Rend l'image du clip `sound` à moitié opaque, grise, ou lui donne un
/// punch, selon `kind`.
fn look(editor: &mut Editor, kind: EditKind, sound: ClipId) -> TestResult {
    if kind == EditKind::SetMotion {
        let punch = crate::Punch {
            at: seconds(1)?,
            strength: crate::level::Level::new(14).map_err(|_| Error::ZeroSpeed)?,
        };
        let motion = crate::Motion {
            punch: vec![punch],
            ..crate::Motion::STILL
        };
        return editor.set_motion(sound, motion);
    }
    if kind == EditKind::SetTransform {
        let opacity =
            crate::Animated::Fixed(crate::level::Level::new(50).map_err(|_| Error::ZeroSpeed)?);
        return editor.set_transform(
            sound,
            Transform {
                opacity,
                ..Transform::IDENTITY
            },
        );
    }
    let saturation = crate::level::Level::new(0).unwrap_or(ColorGrade::NEUTRAL.saturation);
    editor.set_color(
        sound,
        ColorGrade {
            saturation,
            ..ColorGrade::NEUTRAL
        },
    )
}

/// Des effets d'image qui ne sont pas neutres : une LUT.
fn added() -> Vec<crate::ExtensionEffect> {
    let token = |text| crate::EffectToken::new(text).unwrap_or_else(|_| unreachable!());
    vec![crate::ExtensionEffect {
        extension: token("retro"),
        effect: token("grain"),
        enabled: true,
        values: std::collections::BTreeMap::new(),
    }]
}

fn steadied() -> crate::Stabilization {
    crate::Stabilization {
        enabled: true,
        ..crate::Stabilization::OFF
    }
}

fn looked() -> crate::VideoEffects {
    crate::VideoEffects {
        lut: Some(crate::Lut::full("look.cube".to_owned())),
        ..crate::VideoEffects::NEUTRAL
    }
}

/// Chaque opération, défaite, se nomme de l'étiquette que son propre site
/// d'appel pousse — et non de celle du site voisin.
#[test]
fn every_operation_is_undone_under_the_label_its_own_call_site_posts() -> TestResult {
    for kind in ALL {
        let mut stage = staged()?;
        let rank = stage.editor.history_position();
        stage.play(kind)?;
        assert_eq!(
            stage.editor.history_position(),
            rank + 1,
            "{kind:?} n'a poussé aucun pas"
        );
        assert_eq!(stage.editor.undo(), Ok(kind), "{kind:?} défait");
        assert_eq!(stage.editor.redo(), Ok(kind), "{kind:?} refait");
    }
    Ok(())
}
