//! Jusqu'où une fenêtre d'aperçu s'étend quand un fondu la touche
//! (SV-289).
//!
//! # La fenêtre est le **bloc de chaîne**
//!
//! Ses deux bornes sont des **frontières de pièce** — zéro, une coupe, la
//! durée — **strictement extérieures à toute emprise calée**, atteintes
//! en itérant depuis le segment qui tient l'instant. Rien d'autre : ni le
//! début de la suite, ni la fin de l'emprise, ni zéro.
//!
//! # Ce qui tombe quand on écrit la règle autrement
//!
//! Une table de condensés relevée un jour et recopiée ici ne se rejoue
//! pas : le lecteur ne peut ni la contredire ni la reprendre. Celle-ci
//! se rejoue, et chaque ligne dit comment — c'est une **mutation de
//! [`Chain::block`]**, et la colonne de droite nomme les épreuves qui
//! tombent alors.
//!
//! `cargo nextest run -p svarog-render --profile ci --no-fail-fast`,
//! ffmpeg 9.0.1, sur la suite **livrée — 446 épreuves**, dont la
//! référence non mutée est **446 vertes**. Les sept lignes ont été
//! rejouées, une par une, dans un **worktree détaché** de la branche :
//! une passe antérieure, jouée dans l'arbre de travail pendant qu'un
//! autre processus y écrivait, a rendu sept relevés faux sans rien
//! signaler. Une table de mutations n'est vraie que si les sources
//! n'ont pas bougé entre l'écriture de la mutation et la fin de la
//! compilation.
//!
//! | règle écrite à la place du bloc | ce qui tombe |
//! |---|---|
//! | borne aval arrêtée à la **fin de l'emprise** | `the_window_never_stops_inside_a_reach`, `a_fully_faded_montage_takes_the_whole_montage`, `a_sound_fade_on_every_cut_widens_the_picture_block` — **3**, et `preview/fades.rs` **reste vert** |
//! | borne amont partant du **début de l'emprise** | les **six** épreuves de fenêtre d'ici **et** `preview/fades.rs`, qui tombe sur la source à 12 i/s, `D = 1/2` s, trame 76 — **7** |
//! | les deux à la fois | les **sept** mêmes |
//! | un **seul pas** au lieu de la marche | `two_overlapping_reaches_push_both_bounds_further`, `a_fully_faded_montage_takes_the_whole_montage`, `a_sound_fade_on_every_cut_widens_the_picture_block`, et les deux de `pinning` : `a_legacy_interior_bound_is_refused_by_its_frame`, `the_parts_of_the_window_are_those_the_graph_builds` — **5** |
//! | `[début ; fin)` du segment — SV-082 | **11**, dont `preview/fades.rs` et les **deux** épreuves de `preview/refusals.rs` |
//! | `[0 ; durée)` sans condition | **18**, dont `a_segment_no_reach_touches_is_still_the_whole_segment` — mais **pas** `refusals::a_segment_away_from_any_fade_still_renders`, qui n'asserte aucune fenêtre |
//! | emprises de la **seule piste vidéo** | **1**, et c'est `a_sound_fade_on_every_cut_widens_the_picture_block`. Une seule épreuve tient la propriété la plus coûteuse du module ; avant elle, cette case rendait la suite entière verte |
//!
//! **La première ligne est la leçon de la table.** Arrêter la borne
//! aval à la fin de l'emprise **passe** le critère d'octets : sur les
//! géométries que le dépôt rend, aucune trame comparée ne bouge. Ce
//! n'est donc pas le critère qui écarte cette règle, c'est la
//! **propriété** — une borne d'emprise n'est pas une frontière de
//! pièce, et la démonstration que `covers` passe toujours (plus bas)
//! cesse de tenir dès que deux emprises se recouvrent. Une livraison qui
//! croit la réfuter par les octets se trompe d'argument.
//!
//! Les règles « borne d'emprise » ont toutes le même défaut : **elles
//! posent une borne au milieu d'une pièce**. Une pièce retaillée change
//! le début de lecture de sa branche (`compile/capture.rs`) et la phase
//! de son rééchantillonnage (`clip.rs`) ; quand cela se voit, cela se
//! voit à l'octet, et c'est la deuxième ligne. Les deux bornes du bloc,
//! elles, sont des frontières de pièce : chaque branche reçoit mot pour
//! mot ce qu'elle reçoit au rendu entier.
//!
//! **Le bloc est borné par la chaîne ININTERROMPUE, et cette chaîne est
//! celle de TOUTES les pistes non muettes.** Le ticket annonçait qu'il
//! faudrait « remonter la chaîne entière de fondus, jusqu'à zéro sur un
//! montage entièrement fondu » : c'est vrai du montage entièrement
//! fondu, et de lui seul — mais « entièrement fondu » ne se lit pas sur
//! la seule piste image. Un enchaîné **sonore** posé sur chaque coupe,
//! pose ordinaire d'un montage, suffit à porter le bloc **image** à
//! `[0 ; durée)` alors que la piste image ne porte aucun fondu. Ce n'est
//! pas un défaut : c'est le prix de l'inatteignabilité démontrée plus
//! bas, que [`Chain::of`] explique et que
//! `a_sound_fade_on_every_cut_widens_the_picture_block` tient. Ce que
//! cela coûte est chiffré dans `docs/perf/render.md` et part dans
//! **SV-331**.
//!
//! # Ce que le bloc fait au refus de `transitions.rs`
//!
//! [`Unsupported::TransitionAcrossWindow`](crate::Unsupported::TransitionAcrossWindow)
//! devient **inatteignable depuis l'aperçu, par construction** — et non
//! par relâchement : aucune ligne de `transitions.rs` ne change, et
//! `svarog render --range` (SV-081) l'atteint toujours.
//!
//! La démonstration tient en deux lignes. Soit `[W₀ ; W₁)` le bloc et
//! `[a ; b)` une emprise calée que la fenêtre chevauche. Si `a < W₀`,
//! alors `W₀ < b` par le chevauchement, donc `W₀` serait **strictement
//! intérieur** à `[a ; b)`, ce que [`Chain::block`] a exclu ; donc
//! `W₀ ≤ a`. Symétriquement `b ≤ W₁`. Le `covers` de `transitions.rs`
//! passe donc toujours.
//!
//! **L'itération est le pas qui manque à une lecture naïve.** Deux
//! emprises calées qui se recouvrent poussent la borne deux fois, et une
//! règle en un seul pas laisserait la seconde à cheval — c'est
//! exactement ce qui obligerait à écrire un refus conditionné à `D`,
//! qu'il ne faut pas écrire.
//!
//! **Le bornage à zéro et à la durée n'est pas décoratif.** Sur une
//! timeline non gardée, une emprise calée peut sortir de la timeline
//! (en-tête de `compile/transitions/grid.rs`) : sans le bornage, la
//! marche sortirait de la liste des frontières. Elle s'arrête alors sur
//! une borne que l'emprise contient, `covers(whole, reach)` échoue
//! d'abord, et le refus qui sort est
//! [`Error::TransitionOutsideTimeline`](crate::Error::TransitionOutsideTimeline)
//! — celui que ce cas mérite.

use svarog_timeline::{Segment, TimeRange, Timecode, Timeline, TrackId};

use crate::compile::track::video_tracks;
use crate::compile::transitions::grid;
use crate::domain::{Error, overflow};

/// Les frontières de pièce d'une timeline et les emprises calées de ses
/// fondus : de quoi dire jusqu'où une fenêtre d'aperçu s'étend.
pub(in crate::compile) struct Chain {
    /// Zéro, chaque début de segment, la durée — croissantes.
    bounds: Vec<Timecode>,
    /// Les emprises **calées** de tous les fondus des pistes non muettes,
    /// avec la coupe de chacun et l'identifiant de sa piste.
    reaches: Vec<(TrackId, Timecode, TimeRange)>,
    /// Les pistes dont les fondus allongent une branche d'**image** :
    /// les pistes vidéo, du fond vers le haut (SV-401).
    videos: Vec<TrackId>,
}

impl Chain {
    /// Les frontières et les emprises de `timeline`, dont `segments` sont
    /// les segments.
    ///
    /// **Toutes les pistes non muettes**, et non la seule piste vidéo :
    /// c'est cet ensemble-là que `transitions.rs` juge, et c'est donc de
    /// lui que dépend l'inatteignabilité démontrée dans l'en-tête. Les
    /// frontières, elles, viennent des segments, que
    /// [`Timeline::segments`] tire déjà de toutes les pistes.
    ///
    /// **Ce que cela coûte, et pourquoi on le paie quand même.** Un
    /// fondu posé sur une piste **audio** élargit le bloc de la même
    /// façon qu'un fondu d'image : `Track::set_transition` ne regarde
    /// pas la nature de la piste, un enchaîné sonore sur chaque coupe
    /// est une pose ordinaire, et le bloc **image** dégénère alors
    /// jusqu'à `[0 ; durée)` sur un montage dont la piste image n'a
    /// aucun fondu. Restreindre `reaches` à la piste vidéo rendrait le
    /// bloc étroit **et** ferait reparaître
    /// [`Unsupported::TransitionAcrossWindow`](crate::Unsupported::TransitionAcrossWindow)
    /// sur ce montage-là, puisque `transitions::refused` juge l'emprise
    /// audio comme l'autre : c'est la propriété qui tomberait, pas le
    /// coût qui baisserait. Le coût est chiffré
    /// (`docs/perf/render.md`) et part dans **SV-331** ; le filtre ne
    /// serait pas une optimisation mais un refus déplacé.
    ///
    /// # Errors
    ///
    /// [`Error::TransitionShorterThanAFrame`] pour une transition dont
    /// l'emprise ne se calcule pas ; [`Error::TimeOverflow`] si une borne
    /// calée sort de l'étendue de [`Timecode`]. Ce sont celles que
    /// `transitions.rs` prononce déjà sur les mêmes transitions, dans le
    /// même ordre.
    pub(in crate::compile) fn of(timeline: &Timeline, segments: &[Segment]) -> Result<Self, Error> {
        let rate = timeline.settings().frame_rate();
        let frame = Timecode::from_frames(1, rate).map_err(overflow)?;
        let mut bounds: Vec<Timecode> = segments
            .iter()
            .map(|segment| segment.range.start())
            .collect();
        bounds.push(timeline.duration());
        let mut reaches = Vec::new();
        for track in timeline.tracks() {
            if track.muted {
                continue;
            }
            for (&cut, transition) in track.transitions() {
                reaches.push((
                    track.id(),
                    cut,
                    grid::rendered(transition, cut, rate, frame)?,
                ));
            }
        }
        Ok(Self {
            bounds,
            reaches,
            // L'absence de piste vidéo est un refus de `compile()` et non
            // de la fenêtre : la nommer ici avancerait un verdict qui
            // n'appartient pas à ce module. Sans piste vidéo, aucune
            // poignée n'allonge d'image, et la chaîne est simplement sans
            // poignée.
            videos: video_tracks(timeline)
                .map(|videos| videos.iter().map(|track| track.id()).collect())
                .unwrap_or_default(),
        })
    }

    /// Les pistes vidéo, du fond vers le haut.
    pub(in crate::compile) fn videos(&self) -> &[TrackId] {
        &self.videos
    }

    /// L'emprise **calée** du fondu que la piste vidéo `video` pose sur
    /// `cut`, s'il y en a un : celle dont la poignée allonge la branche
    /// d'image de la pièce qui commence — ou finit — là.
    pub(in crate::compile) fn video_reach(
        &self,
        video: TrackId,
        cut: Timecode,
    ) -> Option<TimeRange> {
        self.reaches
            .iter()
            .find(|&&(track, at, _)| track == video && at == cut)
            .map(|&(_, _, reach)| reach)
    }

    /// Le bloc de chaîne qui tient `holding` : de la frontière hors de
    /// toute emprise atteinte en reculant à celle atteinte en avançant.
    ///
    /// `holding` est un segment, donc ses deux bornes sont déjà des
    /// frontières : sans fondu qui les touche, le bloc **est** le
    /// segment, et SV-082 ne bouge pas d'un iota.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si la largeur du bloc sort de l'étendue de
    /// [`Timecode`].
    pub(in crate::compile) fn block(&self, holding: TimeRange) -> Result<TimeRange, Error> {
        let start = self.stepped(holding.start(), Step::Back);
        let end = self.stepped(holding.end(), Step::Forward);
        let width = end.checked_sub(start).map_err(overflow)?;
        TimeRange::new(start, width).map_err(overflow)
    }

    /// `from` déplacé de frontière en frontière tant qu'il tombe
    /// **strictement à l'intérieur** d'une emprise calée ; `from` lui-même
    /// s'il n'y tombe pas.
    ///
    /// La marche se termine : chaque pas prend une frontière strictement
    /// plus loin dans une liste finie, et l'absence de suivante l'arrête.
    fn stepped(&self, from: Timecode, step: Step) -> Timecode {
        let mut at = from;
        while self.inside(at) {
            let Some(next) = self.neighbour(at, step) else {
                break;
            };
            at = next;
        }
        at
    }

    /// La frontière la plus proche de `at` dans la direction `step`.
    fn neighbour(&self, at: Timecode, step: Step) -> Option<Timecode> {
        match step {
            Step::Back => self.bounds.iter().rev().find(|&&bound| bound < at),
            Step::Forward => self.bounds.iter().find(|&&bound| at < bound),
        }
        .copied()
    }

    /// `at` est-il **strictement** intérieur à une emprise calée ?
    ///
    /// Strictement : une borne d'emprise est un point où la fenêtre peut
    /// s'arrêter sans couper le mélange, et c'est ce qui rend le bloc
    /// fini.
    fn inside(&self, at: Timecode) -> bool {
        self.reaches
            .iter()
            .any(|(_, _, reach)| reach.start() < at && at < reach.end())
    }
}

/// Le sens dans lequel une borne de fenêtre se déplace.
#[derive(Debug, Clone, Copy)]
enum Step {
    /// Vers le début du montage.
    Back,
    /// Vers sa fin.
    Forward,
}

#[cfg(test)]
mod tests;
