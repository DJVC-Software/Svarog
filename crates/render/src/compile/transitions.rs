//! Le plan du montage : quels fondus se montent, où leur mélange tombe
//! dans la sortie, et ce qui se refuse plutôt que de se rendre faux.
//!
//! **La convention n'est pas ici.** L'emprise d'un fondu de durée `D`
//! posé sur la coupe `C` est `[C − D/2, C + D/2)`, et cela s'écrit dans
//! le domaine ([`Transition::footprint`]) : l'export OTIO la lit aussi,
//! et deux écritures d'une même règle finiraient par diverger. Ce module
//! la **lit**, la cale sur la trame (`grid.rs`) et en tire trois choses.
//!
//! **1. L'offset du `xfade`.** `xfade` prend deux flux, commence à
//! mélanger à `offset` — un instant de la **sortie**, non de la timeline
//! — et rend `offset + durée(second flux)`. Le mélange doit tomber sur
//! l'emprise, donc `O = reach.start()`, ramené au début de l'intervalle
//! rendu. Aucun cumul d'un fondu au suivant : la longueur rendue après le
//! repli de rang `k` vaut la fin de son emprise **calée**, où
//! `O_{k+1} + D_{k+1}` retombe. Le temps de la sortie **est** celui de la
//! timeline, et le rendu dure ce que `Timeline::duration` annonce.
//!
//! **2. Les poignées**, lues de la même emprise et jamais recalculées
//! (`handles.rs`). Aucun instant de la timeline ne porte le matériau des
//! deux clips : le sortant s'arrête en `C`, l'entrant y commence. Un
//! `xfade` réclame donc `C − reach.start()` de source avant le point
//! d'entrée de l'entrant, et `reach.end() − C` après le point de sortie
//! du sortant — le geste des bancs de montage, et un choix : les autres
//! issues étaient de raccourcir le rendu de `Σ D` (mesuré, 12 trames
//! d'écart pour une tolérance d'une) ou de fabriquer du matériau par
//! `tpad` (mesuré : l'entrant y reste **gelé** pendant tout le mélange).
//!
//! **3. Les refus**, tous prononcés avant qu'un seul nœud ne soit
//! construit, et **tous bornés par ce qu'on rend** : un fondu dont
//! l'emprise ne touche pas l'intervalle demandé n'est jamais jugé, quel
//! que soit son défaut — rendre dix secondes d'un montage de vingt
//! minutes ne se refuse pas pour un fondu posé à la troisième minute
//! (SV-081). Seule exception, une durée dont l'emprise ne se calcule
//! pas — nulle ou négative : on ne sait même pas si elle touche ce qu'on
//! rend — `reach` dit pourquoi c'est un filet et non un chemin.
//!
//! - [`Error::TransitionOutsideTimeline`] quand l'emprise sort de la
//!   timeline **entière** : le fondu est plus long que l'un de ses clips.
//!   `Track::set_transition` le refuse déjà ; un fichier relu sans ses
//!   règles le porte quand même.
//! - [`Unsupported::TransitionAcrossWindow`] quand la borne de la
//!   **fenêtre** — et elle seule — traverse l'emprise. Mesuré : l'offset
//!   devient négatif et ffmpeg sort en **0** en rendant 31 trames pour
//!   1,1 s demandée. Un fondu **contenu** s'y rend ; un fondu qui n'y
//!   touche pas n'est pas monté.
//! - [`Error::TransitionShorterThanAFrame`], plus large que la mesure et
//!   sciemment : l'effondrement silencieux de `xfade` ne commence que
//!   sous le millième de seconde, mais le compilateur quantifie chaque
//!   branche à la grille (`fps=`), et sous la trame ce que le fondu
//!   montre n'est plus ce qu'on a demandé (SV-075).
//! - [`Error::TransitionWithoutHandle`] quand un clip n'a pas sa
//!   poignée, **et de quel côté** : avancer le point d'entrée de
//!   l'entrant et reculer le point de sortie du sortant sont deux gestes
//!   différents. C'est le refus le plus nécessaire — mesuré, la poignée
//!   de **queue** absente laisse ffmpeg rendre 125 trames et un conteneur
//!   de 5.000000 s — la durée parfaite — **sans le fondu**, en code de
//!   sortie 0. Aucune sonde de durée ne le voit.
//!
//! **4. Le calage de l'emprise** (`grid.rs`, SV-284), qui précède les
//! trois lectures ci-dessus — et qui, depuis SV-289, **porte aussi la
//! lecture du domaine** : [`grid::rendered`] compose les deux, et c'est
//! elle que `compile/single/chain.rs` appelle pour dire jusqu'où une
//! fenêtre d'aperçu s'étend. La garde de trame borne `D`, jamais sa
//! moitié, et une demi-emprise hors grille laissait sans compte entier
//! de trames les pièces que les poignées élargissent — donc non
//! épinglées (`pin.rs`), et comptant faux dès que la source n'a pas la
//! cadence de la timeline (table de `grid.rs`). C'est donc la largeur
//! **calée** que [`Fade::duration`] porte, et non le `D` posé. Une
//! asymétrie, et une seule : [`Error::TransitionShorterThanAFrame`] juge
//! le `D` du **domaine**, sinon un fondu d'un centième de seconde se
//! calerait à deux trames et ne serait plus jamais refusé.
//!
//! **Le refus se juge sur la coupe, jamais sur une pièce retaillée**
//! (SV-081) : `Track::transition_at` compare sa clé par égalité exacte,
//! et une pièce retaillée ne commence plus à la coupe.
//!
//! **Une piste muette ne porte aucun fondu**, et une coupe dont aucune
//! pièce ne commence à l'instant — les deux clips désactivés, donc un
//! trou d'un seul tenant — n'en porte pas davantage. Un seul des deux
//! désactivé se monte : il occupe sa place en noir, et le fondu se fait
//! depuis ou vers ce noir.
//!
//! [`Transition::footprint`]: svarog_timeline::Transition::footprint

use svarog_media::MediaIndex;
use svarog_timeline::{
    FrameRate, TimeRange, Timecode, Timeline, Track, TrackId, Transition, TransitionKind,
};

use crate::domain::{Error, Unsupported};

use self::handles::{handles, without_handle};
use super::overflow;

// `grid` est ouvert à tout le compilateur : `compile/single/chain.rs` lit
// la même emprise rendue pour dire jusqu'où une fenêtre d'aperçu s'étend
// (SV-289), et la règle reste écrite une fois.
pub(in crate::compile) mod grid;
// `handles` s'ouvre pour la même raison : `compile/single/pinning.rs` lit
// les deux poignées d'une emprise plutôt que de les recalculer.
pub(in crate::compile) mod handles;

/// Un fondu retenu : sa coupe, sa forme, sa durée, les deux poignées que
/// son emprise réclame, et l'instant de la sortie où le mélange commence.
#[derive(Debug, Clone)]
pub(super) struct Fade {
    /// Instant de timeline où les deux clips se touchent.
    pub(super) cut: Timecode,
    /// Forme, que `xfade` nomme (`fade`, `fadeblack`, `fadewhite`).
    pub(super) kind: TransitionKind,
    /// Durée du mélange **rendu** : la largeur de l'emprise calée sur la
    /// trame (`grid.rs`), et non le `D` posé.
    pub(super) duration: Timecode,
    /// `C − reach.start()` : ce que l'**entrant** donne avant son point
    /// d'entrée, en temps de piste.
    pub(super) head: Timecode,
    /// `reach.end() − C` : ce que le **sortant** donne après son point de
    /// sortie, en temps de piste.
    pub(super) tail: Timecode,
    /// `O` de `xfade` : le début de l'emprise, ramené au début de
    /// l'intervalle rendu.
    pub(super) offset: Timecode,
}

/// Ce qu'il y a à monter : la fenêtre appliquée, les fondus jugés.
pub(super) struct Plan {
    /// Les pièces du montage, dans l'ordre (`window.rs`).
    pub(super) pieces: Vec<TimeRange>,
    /// L'intervalle rendu : la fenêtre s'il y en a une, la timeline
    /// entière sinon.
    pub(super) rendered: TimeRange,
    /// Les fondus retenus, par piste et par coupe croissante. Une piste
    /// sans fondu n'y figure pas.
    fades: Vec<(TrackId, Vec<Fade>)>,
}

impl Plan {
    /// Les fondus de `track`, par coupe croissante ; vide si elle n'en
    /// porte aucun. Le fondu de rang `k` sépare la suite de pièces de
    /// rang `k` de celle de rang `k + 1` (`fade.rs`) : sa coupe commence
    /// toujours une pièce, ce que `plan` a vérifié en le retenant.
    pub(super) fn fades(&self, track: TrackId) -> &[Fade] {
        self.fades
            .iter()
            .find(|(id, _)| *id == track)
            .map_or(&[], |(_, fades)| fades.as_slice())
    }
}

/// Ce qu'un fondu doit connaître hors de sa piste pour être jugé.
pub(super) struct Planning<'a> {
    /// Les pièces du montage, dans l'ordre.
    pub(super) pieces: Vec<TimeRange>,
    /// L'intervalle rendu : c'est lui qui borne tous les refus.
    pub(super) rendered: TimeRange,
    /// La timeline entière, `[0, durée)`. Une emprise qui en sort est un
    /// fondu plus long que ses clips, non une affaire de fenêtre : les
    /// deux refus portent des noms différents.
    pub(super) whole: TimeRange,
    /// Cadence : la grille où l'emprise se cale, la trame du refus.
    pub(super) rate: FrameRate,
    /// Où sont les médias : la poignée de queue se borne à leur durée.
    pub(super) media: &'a MediaIndex,
}

/// Le plan de `timeline` : ses pièces, et les fondus de chaque piste.
///
/// # Errors
///
/// [`Error::TransitionOutsideTimeline`] pour une emprise qui sort de la
/// timeline ; [`Error::Unsupported`] pour une transition que la borne de
/// la fenêtre traverse ; [`Error::TransitionShorterThanAFrame`] ;
/// [`Error::TransitionWithoutHandle`] ; [`Error::UnknownMedia`] et
/// [`Error::SpeedOutOfRange`] d'un clip dont la poignée se calcule ;
/// [`Error::TimeOverflow`] si un instant sort de l'étendue de
/// [`Timecode`].
pub(super) fn plan(timeline: &Timeline, planning: Planning<'_>) -> Result<Plan, Error> {
    let mut fades = Vec::new();
    for track in timeline.tracks() {
        if track.muted {
            continue;
        }
        let planned = of_track(track, &planning)?;
        if !planned.is_empty() {
            fades.push((track.id(), planned));
        }
    }
    Ok(Plan {
        pieces: planning.pieces,
        rendered: planning.rendered,
        fades,
    })
}

/// Les fondus que `track` monte, par coupe croissante :
/// `Track::transitions` les rend déjà dans cet ordre.
fn of_track(track: &Track, planning: &Planning<'_>) -> Result<Vec<Fade>, Error> {
    let frame = Timecode::from_frames(1, planning.rate).map_err(overflow)?;
    let mut fades = Vec::new();
    for (&cut, transition) in track.transitions() {
        if let Some(fade) = retained(track, planning, (cut, transition), frame)? {
            fades.push(fade);
        }
    }
    Ok(fades)
}

/// Le fondu `at` monté, ou `None` s'il n'y a rien à monter : son emprise
/// est hors de l'intervalle rendu, ou aucune pièce ne commence à sa
/// coupe.
///
/// L'ordre des contrôles est le contrat du module : le chevauchement
/// **avant tout refus**, pour qu'aucun refus ne porte sur ce qu'on ne
/// rend pas. Seul le **calage** le précède (SV-284), pour que le
/// chevauchement porte sur l'emprise qu'on rend ; ce qu'il concède est
/// écrit dans l'en-tête de [`grid`].
fn retained(
    track: &Track,
    planning: &Planning<'_>,
    at: (Timecode, &Transition),
    frame: Timecode,
) -> Result<Option<Fade>, Error> {
    let (cut, transition) = at;
    // Calé d'abord : tout ce qui suit porte sur l'emprise qu'on rend.
    let reach = grid::rendered(transition, cut, planning.rate, frame)?;
    if !planning.rendered.overlaps(&reach) {
        return Ok(None);
    }
    refused(planning, (cut, transition), (reach, frame))?;
    let Some(rank) = planning
        .pieces
        .iter()
        .position(|piece| piece.start() == cut)
    else {
        return Ok(None);
    };
    let handles = handles(reach, cut)?;
    if let Some((side, missing)) = without_handle(track, planning, rank, handles)? {
        return Err(Error::TransitionWithoutHandle {
            at: cut,
            side,
            missing,
        });
    }
    let offset = reach
        .start()
        .checked_sub(planning.rendered.start())
        .map_err(overflow)?;
    Ok(Some(Fade {
        cut,
        kind: transition.kind.clone(),
        duration: reach.duration(),
        head: handles.head,
        tail: handles.tail,
        offset,
    }))
}

/// Les trois refus que l'emprise et la durée prononcent, dans l'ordre du
/// plus large au plus étroit : hors de la timeline, hors de la fenêtre,
/// sous la trame.
fn refused(
    planning: &Planning<'_>,
    at: (Timecode, &Transition),
    bounds: (TimeRange, Timecode),
) -> Result<(), Error> {
    let (cut, transition) = at;
    let (reach, frame) = bounds;
    if !covers(planning.whole, reach) {
        return Err(Error::TransitionOutsideTimeline { at: cut });
    }
    if !covers(planning.rendered, reach) {
        return Err(Error::Unsupported {
            what: Unsupported::TransitionAcrossWindow,
        });
    }
    if transition.duration < frame {
        return Err(Error::TransitionShorterThanAFrame { at: cut, frame });
    }
    Ok(())
}

/// `outer` contient-il `inner` tout entier ?
fn covers(outer: TimeRange, inner: TimeRange) -> bool {
    outer.start() <= inner.start() && inner.end() <= outer.end()
}

#[cfg(test)]
mod tests;
