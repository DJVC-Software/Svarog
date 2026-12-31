//! Les huit gardes d'entrée, une par une.
//!
//! La règle de la trame n'est ni dans `check_placement` ni dans
//! `check_invariants` (en-tête du module) : **chaque opération porte sa
//! propre garde**, et rien d'autre ne la rattrape. Une garde qu'on
//! retirerait ne faisait tomber aucune épreuve avant ce fichier — les
//! tirages des propriétés passent par `frame_ticks` et ne sortent plus
//! jamais de la grille, et seules `add_clip`, `add_layer` et `split`
//! avaient un refus éprouvé.
//!
//! `1/3` s à 25 i/s tombe entre la huitième trame (8/25 s) et la
//! neuvième : c'est la valeur que chaque ligne emploie, comme instant,
//! comme écart ou comme borne d'intervalle selon ce que l'opération
//! reçoit.

use super::*;

/// L'état sur lequel chaque garde se joue : trois clips d'une seconde
/// posés à 0, 1 et 2 s, et le catalogue de leur média — de quoi laisser
/// chaque opération **aboutir** si son instant était sur la trame, sans
/// quoi le refus ne prouverait rien.
struct Played {
    timeline: Timeline,
    track: TrackId,
    clips: Vec<Clip>,
    catalog: MediaCatalog,
}

impl Played {
    /// Un état neuf, qu'aucune opération n'a touché.
    fn new() -> Result<Self, Error> {
        let mut timeline = timeline()?;
        let track = timeline.add_track(TrackKind::Video, "V1")?;
        let mut clips = Vec::with_capacity(3);
        let mut catalog = MediaCatalog::new();
        for at in 0..3 {
            let clip = seconds_at(&mut timeline, at, 1)?;
            timeline.add_clip(track, clip.clone())?;
            catalog.insert(MediaRef {
                id: clip.media,
                duration: Timecode::new(10, 1)?,
                has_video: true,
                audio_channels: 0,
                frame_rate: None,
            });
            clips.push(clip);
        }
        Ok(Self {
            timeline,
            track,
            clips,
            catalog,
        })
    }

    /// Les intervalles des clips de la piste, dans l'ordre de l'index :
    /// de quoi dire qu'un refus n'a rien écrit.
    fn spans(&self) -> Result<Vec<TimeRange>, Error> {
        let track = self
            .timeline
            .track(self.track)
            .ok_or(Error::UnknownTrack { track: self.track })?;
        track.clips().values().map(Clip::timeline_range).collect()
    }
}

/// Une opération gardée : son nom, et de quoi la jouer sur un état neuf
/// avec la valeur hors trame que sa garde doit refuser.
type Guarded = (
    &'static str,
    Box<dyn Fn(&mut Played, Timecode) -> Result<(), Error>>,
);

/// Les huit opérations qui reçoivent un instant, un écart ou une borne
/// d'intervalle de l'appelant.
fn guarded() -> Result<[Guarded; 8], Error> {
    let span = TimeRange::new(Timecode::new(1, 3)?, Timecode::new(1, 1)?)?;
    Ok([
        ("insert", Box::new(insert)),
        ("overwrite", Box::new(overwrite)),
        (
            "split",
            Box::new(|played, at| played.timeline.split(played.track, at).map(drop)),
        ),
        ("trim", Box::new(trim)),
        ("move_clip", Box::new(move_clip)),
        (
            "slide",
            Box::new(|played, at| {
                let clip = played.clips[1].id;
                played.timeline.slide(clip, at, &played.catalog)
            }),
        ),
        (
            "lift",
            Box::new(move |played, _| played.timeline.lift(played.track, span)),
        ),
        (
            "extract",
            Box::new(move |played, _| played.timeline.extract(span)),
        ),
    ])
}

/// `insert` reçoit l'instant par [`Insertion`].
fn insert(played: &mut Played, at: Timecode) -> Result<(), Error> {
    let insertion = Insertion {
        track: played.track,
        at,
        ripple_all_tracks: false,
    };
    played
        .timeline
        .insert(played.clips[0].clone(), insertion)
        .map(drop)
}

/// `overwrite` le reçoit nu.
fn overwrite(played: &mut Played, at: Timecode) -> Result<(), Error> {
    let clip = &played.clips[0];
    played
        .timeline
        .overwrite(played.track, at, clip.clone())
        .map(drop)
}

/// `trim` ne reçoit pas un instant mais un **écart**, que la garde juge
/// de la même façon.
fn trim(played: &mut Played, delta: Timecode) -> Result<(), Error> {
    let trim = Trim {
        edge: Edge::Out,
        delta,
        mode: TrimMode::Plain,
    };
    played
        .timeline
        .trim(played.clips[2].id, trim, &played.catalog)
}

/// `move_clip` reçoit l'instant par [`Move`].
fn move_clip(played: &mut Played, at: Timecode) -> Result<(), Error> {
    let to = Move {
        track: played.track,
        at,
    };
    played
        .timeline
        .move_clip(played.clips[2].id, to, &played.catalog)
}

/// La garde de la **durée**, que celle de l'instant ne rattrape pas.
///
/// `insert` et `overwrite` en portent deux — l'instant, puis la durée
/// que le clip occupera sur la piste. Le tableau ci-dessus ne fait varier
/// que l'instant : retirer `self.on_grid(clip.timeline_range()?.duration())?`
/// d'`insert` ne faisait tomber aucune épreuve, mutation jouée.
///
/// Une durée hors trame ne se pose pas au clavier : elle naît d'une
/// **vitesse**. Une seconde de source à vitesse 3 occupe `1/3` s de piste,
/// la valeur hors grille de ce module.
#[test]
fn the_duration_a_clip_takes_is_guarded_as_well_as_the_instant() -> TestResult {
    let expected = off((1, 3), (8, 25))?;
    for name in ["insert", "overwrite"] {
        let mut played = Played::new()?;
        let before = played.spans()?;
        let mut clip = played.clips[0].clone();
        clip.speed = Ratio::new(3, 1)?;
        // L'instant est sur la trame : seule la durée peut refuser.
        let at = Timecode::new(3, 1)?;
        let issue = if name == "insert" {
            let insertion = Insertion {
                track: played.track,
                at,
                ripple_all_tracks: false,
            };
            played.timeline.insert(clip.clone(), insertion).map(drop)
        } else {
            played
                .timeline
                .overwrite(played.track, at, clip.clone())
                .map(drop)
        };
        assert_eq!(
            issue,
            Err(expected.clone()),
            "{name} : la durée n'est pas gardée"
        );
        assert_eq!(played.spans()?, before, "{name} a écrit");
        played.timeline.check_invariants()?;
    }
    Ok(())
}

#[test]
fn every_guarded_operation_refuses_a_value_off_the_frame() -> TestResult {
    let third = Timecode::new(1, 3)?;
    let expected = off((1, 3), (8, 25))?;
    for (name, play) in guarded()? {
        let mut played = Played::new()?;
        let before = played.spans()?;
        assert_eq!(
            play(&mut played, third),
            Err(expected.clone()),
            "{name} : la trame n'est pas gardée"
        );
        assert_eq!(played.spans()?, before, "{name} a écrit");
        played.timeline.check_invariants()?;
    }
    Ok(())
}
