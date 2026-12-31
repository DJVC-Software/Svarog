//! L'emprise d'un fondu, calée sur la grille des trames de sortie
//! (SV-284).
//!
//! **Le motif, et il est mesuré.** L'emprise `[C − D/2, C + D/2)` que le
//! domaine écrit ne tombe sur la trame que si `D/2` en vaut un nombre
//! entier. Sinon les deux pièces que les poignées élargissent ne valent
//! aucun compte entier de trames, et `pin.rs` les laisse telles quelles
//! — or l'épinglage est précisément ce qui rattrape le compte que `fps=`
//! rate dès que la source n'a pas la cadence de la timeline. Une pièce
//! non épinglée sur une telle source rend donc un compte faux.
//!
//! Rendu sur ffmpeg 9.0.1, géométrie de `tests/common/faded.rs` — 5 s,
//! coupe à 2 s, **125 trames** attendues —, en ne faisant varier que la
//! cadence des **médias sources** :
//!
//! | `D`    | `D/2` en trames | 12 i/s  | 25 i/s | 30 i/s  | 30000/1001 |
//! |--------|-----------------|---------|--------|---------|------------|
//! | 2/25 s | 1               | 125     | 125    | 125     | 125        |
//! | 2/5 s  | 5               | 125     | 125    | 125     | 125        |
//! | 1/25 s | 0,5             | 125     | 125    | 125     | 125        |
//! | 3/25 s | 1,5             | **124** | 125    | 125     | 125        |
//! | 1/4 s  | 3,125           | **124** | 125    | 125     | 125        |
//! | 1/2 s  | 6,25            | 125     | 125    | 125     | 125        |
//! | 1 s    | 12,5            | **126** | 125    | **126** | **126**    |
//! | 3/2 s  | 18,75           | **126** | 125    | 125     | 125        |
//!
//! Les deux premières lignes sont les seules dont `D/2` vaut un nombre
//! entier de trames : elles sont épinglées, et aucune n'est fausse. Les
//! six autres ne le sont pas, et six de leurs vingt-quatre cellules le
//! sont. **La colonne 25 i/s est entièrement juste** — c'est la cadence
//! à laquelle `tests/transitions/counts.rs` écrivait ses deux médias,
//! celle de sa propre timeline : il mesurait l'épinglage là où
//! l'épinglage n'a rien à réparer, et c'est de là que venait le
//! « il n'y a pas de trame perdue » de ce ticket.
//!
//! `D = 1 s` n'a rien d'un cas de bord : elle vaut 25 trames pleines,
//! elle est **sur la grille**, et elle coûte une trame sur trois
//! cadences de source sur quatre.
//!
//! **Pourquoi caler l'emprise plutôt que contraindre `D`.** Les deux
//! réparent le compte ; seul le calage laisse `D` posable telle quelle.
//! Contraindre `D` à un nombre pair de trames refuserait `1/4`, `1/2`,
//! `1` et `3/2` s — les durées usuelles du dépôt —, resserrerait un
//! contrat MCP publié, et à 30000/1001 ne laisserait plus jamais légale
//! une durée en secondes rondes. Le calage ne touche ni le domaine ni
//! ses types.
//!
//! **Pourquoi vers le haut des deux côtés.** Descendre la fin plutôt que
//! la monter donne à `D = 1/25 s` une emprise de largeur **nulle** ;
//! mesuré, le rendu tombe alors à 76 trames. Et monter d'un côté
//! seulement décentrerait le mélange, que SV-075 prend sur la coupe.
//!
//! **Ce que cela coûte, et ce n'est pas rien** : le mélange rendu peut
//! durer jusqu'à deux trames de plus que le `D` posé, **sans jamais les
//! atteindre**. Avec `C` sur la grille, la largeur rendue vaut
//! `2 · ceil(d/2)` trames pour un `D` de `d` trames, donc un excès de
//! `2 · ceil(d/2) − d` : nul pour `d` pair, une trame pour `d` impair,
//! et il tend vers deux juste **au-dessus** d'un compte pair. Le pire
//! cas mesuré est `D = 21/250` s à
//! 25 i/s — 2,1 trames, légale, la garde de trame n'exigeant qu'une —,
//! qui rend `xfade=duration=0.16`, quatre trames : **1,9 trame de plus
//! que le `D` posé** (`compile/tests/fades/wiring.rs`). Les bords de
//! l'emprise restent purs — `xfade` est à progression nulle en
//! `offset` —, seules les pondérations intermédiaires bougent.
//!
//! **Ce qui n'est pas couvert, et c'est une timeline non gardée.** Un
//! projet antérieur à SV-266, que le domaine relit tel quel, n'a ni sa
//! coupe ni sa durée sur la trame, et le calage y coûte trois choses.
//! (1) Le mélange se **décentre** après calage comme avant, la coupe
//! n'étant plus au milieu de la fenêtre calée. (2) La fin calée peut
//! sortir de la timeline, et le refus change alors de nom : mesuré par
//! `a_snapped_reach_can_leave_an_unguarded_timeline`
//! (`compile/transitions/tests/refusals.rs`), 25 i/s, coupe en 1,01 s,
//! entrant de 0,02 s, `D = 1/50` s — emprise `[1,00 ; 1,02)`, calée
//! `[1,00 ; 1,04)` pour une timeline qui finit en 1,03 s — passe de
//! `TransitionShorterThanAFrame` à `TransitionOutsideTimeline`. (3) Les
//! pièces élargies **restent non épinglées**, leur autre borne venant du
//! clip (`compile/pin.rs`). C'est **SV-286** qui cale ces bornes-là, et
//! non ce module.
//!
//! **L'export OTIO ne suit pas, et c'est écrit ici parce que rien
//! d'autre ne le dit.** `project/src/otio/track.rs` lit
//! [`Transition::footprint`](svarog_timeline::Transition::footprint) —
//! l'emprise du **domaine** — pour ses `in_offset` et `out_offset` ;
//! ce module cale. Les deux adaptateurs divergent donc de
//! `ceil(D/2) − D/2`, soit jusqu'à une trame par côté : sur
//! `fixtures::with_transition`, l'export écrit `1/4` s de chaque côté
//! quand le rendu pose `7/25` — `3/100` s d'écart. C'est exactement la
//! divergence que SV-075 a posé l'emprise dans le domaine pour éviter,
//! et `the_otio_offsets_are_the_two_halves_of_the_footprint` ne
//! l'empêche plus : il lit la même source que l'export. **SV-296** la
//! tranche ; elle n'est pas arbitrée ici.
//!
//! **Ce que le calage concède à son appelant, et c'est écrit plutôt que
//! découvert.** [`snapped`] précède le test de chevauchement de
//! `transitions::retained` — à dessein, pour que chevauchement, refus,
//! poignées et `offset` portent tous sur l'emprise qu'on rend. Mais
//! [`snapped`] peut sortir en [`Error::TimeOverflow`], si bien qu'un
//! fondu hors de l'intervalle rendu, qui sortait par `Ok(None)`, peut
//! désormais faire échouer la compilation entière. Aucune opération
//! gardée n'y mène : les instants concernés sont aux bornes de
//! [`Timecode`] (`a_reach_whose_end_alone_overflows_is_an_overflow`), et
//! une timeline relue par `Track::unvalidated` est le seul chemin qui en
//! porterait. Le **verdict** de chevauchement, lui, ne bouge pas : les
//! bornes d'une fenêtre demandable tombant sur la trame (`domain/range.rs`),
//! `W₀ < b ⟺ W₀ < above(b)` et `below(a) < W₁ ⟺ a < W₁`.

use svarog_timeline::{FrameRate, Operation, TimeRange, Timecode, Transition};

use crate::domain::Error;

use super::super::overflow;

/// L'emprise **rendue** du fondu posé sur `cut` : celle du domaine, calée
/// sur la grille de `rate`.
///
/// C'est la seule emprise que le compilateur juge, monte et compte, et
/// c'est pourquoi les deux lectures — celle du domaine et le calage — ne
/// se composent qu'ici : `transitions.rs` la reçoit pour ses refus et ses
/// poignées, `compile/single/chain.rs` pour dire jusqu'où une fenêtre
/// d'aperçu s'étend (SV-289). Deux compositions écriraient deux fois la
/// même règle.
///
/// # Errors
///
/// [`Error::TransitionShorterThanAFrame`] pour une durée nulle ou
/// négative, dont l'emprise ne se calcule pas ; [`Error::TimeOverflow`]
/// si une borne sort de l'étendue de [`Timecode`].
pub(in crate::compile) fn rendered(
    transition: &Transition,
    cut: Timecode,
    rate: FrameRate,
    frame: Timecode,
) -> Result<TimeRange, Error> {
    snapped(reach(transition, cut, frame)?, rate)
}

/// L'emprise du fondu de `cut`, lue du domaine.
///
/// [`Transition::footprint`](svarog_timeline::Transition::footprint) ne
/// documente que deux refus, et **les deux sont nommés ici** : le
/// débordement, et la durée nulle ou négative, que le type ne ferme pas
/// mais qu'aucun appelant ne peut amener — `set_transition` la refuse, et
/// la relecture d'un fichier aussi (`Track::unvalidated`). Un bras
/// générique ferait sortir sous le nom de la trame une variante que le
/// domaine ajouterait demain ; le reste suit la politique du crate pour
/// un contrat rompu de l'autre côté (`domain/overflow.rs`).
fn reach(transition: &Transition, cut: Timecode, frame: Timecode) -> Result<TimeRange, Error> {
    match transition.footprint(cut) {
        Ok(reach) => Ok(reach),
        Err(svarog_timeline::Error::EmptyRange { .. }) => {
            Err(Error::TransitionShorterThanAFrame { at: cut, frame })
        }
        Err(other) => Err(overflow(other)),
    }
}

/// `reach` élargi à la plus petite fenêtre de trames de `rate` qui le
/// contient : début descendu à la trame qui le porte, fin montée à la
/// première trame qui ne commence pas avant elle.
///
/// Une emprise déjà sur la grille en ressort inchangée : le calage est
/// sans effet là où il n'y a rien à caler.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si un numéro de trame, ou l'instant qu'il
/// désigne, sort de l'étendue de [`Timecode`].
pub(super) fn snapped(reach: TimeRange, rate: FrameRate) -> Result<TimeRange, Error> {
    let start = below(reach.start(), rate)?;
    let end = above(reach.end(), rate)?;
    // `start ≤ reach.start() < reach.end() ≤ end` : la fenêtre calée est
    // au moins aussi large que l'emprise, donc jamais vide.
    // `TimeRange::new` ne refuse ici que par débordement.
    let width = end.checked_sub(start).map_err(overflow)?;
    TimeRange::new(start, width).map_err(overflow)
}

/// `at` descendu au début de la trame de `rate` qui le contient.
fn below(at: Timecode, rate: FrameRate) -> Result<Timecode, Error> {
    let frame = at.frame_containing(rate).map_err(overflow)?;
    Timecode::from_frames(frame, rate).map_err(overflow)
}

/// `at` monté au début de la première trame de `rate` qui ne commence
/// pas avant lui ; `at` lui-même quand il en est une.
fn above(at: Timecode, rate: FrameRate) -> Result<Timecode, Error> {
    let frame = at.frame_containing(rate).map_err(overflow)?;
    let holding = Timecode::from_frames(frame, rate).map_err(overflow)?;
    if holding == at {
        return Ok(holding);
    }
    let next = frame.checked_add(1).ok_or_else(|| {
        overflow(svarog_timeline::Error::Overflow {
            operation: Operation::FramesAt(at, rate),
        })
    })?;
    Timecode::from_frames(next, rate).map_err(overflow)
}

#[cfg(test)]
mod tests;
