//! La fenêtre à compiler pour rendre **une** trame, et où cette trame
//! tombe dans ce que la fenêtre rend (SV-082).
//!
//! # La fenêtre ne descend **jamais** sous le segment entier
//!
//! Elle peut en revanche le dépasser : dès qu'un fondu ouvre ou ferme le
//! segment, la fenêtre est le **bloc de chaîne** qui le tient, et
//! `single/chain.rs` dit jusqu'où (SV-289). Ce qui suit est la mesure qui
//! interdit de descendre en dessous ; ce qui oblige à monter au-dessus
//! est dans `chain.rs`, et les deux mesures disent la même chose : une
//! borne de fenêtre posée **au milieu d'une pièce** rend une autre trame.
//!
//! La lecture littérale du ticket — une fenêtre d'une trame, et rien à
//! changer ailleurs — rend **une autre trame** dès que la source n'a pas
//! la cadence du projet. `clip.rs` ramène chaque branche à sa première
//! trame captée (`setpts=PTS-STARTPTS`) puis la rééchantillonne (`fps`) :
//! l'ancre de cette grille est le **début de la pièce**, et rétrécir la
//! pièce la déplace. `pin.rs` épingle un **compte** sur une **durée** ;
//! il ne dit rien de l'ancre, et l'ancre décide de l'identité d'une
//! trame.
//!
//! **Rogner la fin de la pièce la déplace aussi**, et c'est plus
//! retors : `capture.rs` fait descendre le début de lecture d'une
//! branche à la trame de source qui le contient **quand, et seulement
//! quand**, `[S, E)` ne capte aucune trame. `E` vient de la durée de la
//! pièce. Une fenêtre qui s'arrête à `at + 1/R` donne donc un `E` plus
//! proche que celui du rendu entier, et le test bascule dans l'autre
//! sens : `trim=start=` diffère, `setpts=PTS-STARTPTS` réancre sur une
//! autre trame de source, et l'aperçu rend celle d'**avant**. Le défaut
//! n'est même pas uniforme dans un segment — à l'index 0 la fenêtre fait
//! une trame et ne capte rien, à l'index 1 elle en fait deux et capte.
//!
//! Mesuré sur ffmpeg 9.0.1 avec le graphe exact du compilateur, md5 du
//! tampon RGBA comparé au rendu entier, sur deux géométries :
//!
//! | fenêtre                       | un clip `[0, 2)`, 30 instants | montage à quatre segments, 6 instants × 4 cadences |
//! |-------------------------------|-------------------------------|----------------------------------------------------|
//! | `[t, t + 1/R)`                | **18/30** à 30 i/s, 23/30 à 12 | —                                                  |
//! | `[début du segment, t + 1/R)` | 30/30                         | **20/24**                                          |
//! | `[début, **fin** du segment)` | 30/30                         | **24/24**                                          |
//!
//! Le montage est celui de `render/tests/preview/lab.rs::cut_and_gap` :
//! deux coupes à 0,96 s et 2,04 s, qui ne tombent sur la grille d'aucune
//! des quatre sources. Les quatre désaccords de la ligne du milieu sont
//! les indices 0 des deux segments tardifs à 12 i/s, et l'indice 3 du
//! dernier à 30 et à 30000/1001. La première ligne vient de la mesure
//! sur trente instants de la première livraison ;
//! `a_one_frame_window_renders_another_frame` en rejoue deux points à
//! chaque exécution.
//!
//! # Ce que l'ancrage au segment entier donne
//!
//! - **Les mêmes bornes que le rendu entier, par construction.** La
//!   pièce compilée *est* le segment, donc `source_bounds` et
//!   `capture.rs` reçoivent mot pour mot ce qu'ils reçoivent au rendu
//!   entier. L'égalité ne repose plus sur un cas favorable.
//! - **Une seule pièce, donc une seule branche**, dont la durée vaut un
//!   compte entier de trames que `pin.rs` épingle.
//! - **Aucune coupe à l'intérieur** : une coupe commence toujours une
//!   pièce, et la seule du segment est son début.
//! - **Rien de décodé en trop, à une condition.** `-frames:v 1` arrête
//!   la sortie image sur la trame que `select` retient, mais ffmpeg ne
//!   s'arrête qu'une fois **toutes** ses sorties finies : la sortie
//!   audio jetée tire le son de tout le segment, et le décodeur vidéo
//!   décode avec elle. C'est `-frames:a 1` qui ferme ce chemin
//!   (`ffmpeg/frame/graph.rs`) ; avec lui, le segment entier coûte
//!   exactement ce que coûtait la fenêtre d'une trame — 196 ms contre
//!   192 à `t = 1 s`, mesuré (`docs/perf/render.md`).
//! - **Aucune coupe à fondu à cheval.** Tant que la fenêtre était le
//!   segment, une emprise **rendue** qui le chevauchait sans y tenir
//!   sortait en
//!   [`Unsupported::TransitionAcrossWindow`](crate::Unsupported::TransitionAcrossWindow)
//!   — des deux côtés de la coupe, l'emprise débordant des deux côtés.
//!   ~~Élargir la fenêtre pour la couvrir ne suffirait pas : une suite
//!   commence précisément sur une coupe à fondu, et il faudrait remonter
//!   la chaîne entière.~~ **C'est fait, et la chaîne entière n'était pas
//!   nécessaire** : la fenêtre remonte jusqu'à la première frontière de
//!   **pièce** hors de toute emprise, et redescend de même vers l'aval
//!   (`single/chain.rs`, SV-289). Le refus n'est pas relâché — aucune
//!   ligne de `transitions.rs` ne bouge, et `svarog render --range`
//!   (SV-081) l'atteint encore : il devient **inatteignable depuis
//!   l'aperçu par construction**, `chain.rs` portant la démonstration.
//!   Le second obstacle du ticket — une pièce non épinglée — est
//!   **fermé par SV-284 pour une timeline dont les bornes tombent sur la
//!   trame** ; une timeline relue d'un fichier antérieur à SV-266 garde
//!   une pièce de fondu sans compte de trames (`compile/pin.rs`), et
//!   c'est le seul refus résiduel de l'aperçu (`single/pinning.rs`),
//!   celui que **SV-286** fera disparaître.
//!
//! # Un instant hors grille est **calé**, pas refusé
//!
//! `domain/range.rs` refuse une borne d'**intervalle** hors trame, et
//! écrit son motif : l'assouplir demanderait de dire à quelle trame un
//! instant s'arrondit, « c'est-à-dire une grammaire d'intervalle ». Un
//! **point** n'a pas de grammaire — « qu'y a-t-il à l'écran à `t` » a une
//! seule réponse, la trame qui contient `t` —, et `capture.rs` emploie
//! déjà [`Timecode::frame_containing`] pour exactement cette question. Le
//! refus serait au demeurant intenable : à 30000/1001 i/s **aucune
//! seconde ronde n'est sur la grille** (`domain/range.rs`), et un aperçu
//! refusé à 2 s ne servirait personne. Le calage n'est pas silencieux —
//! l'instant calé revient dans
//! [`Frame::pts`](svarog_media::Frame::pts) —, donc il n'est pas un
//! mensonge.

use svarog_timeline::{Segment, TimeRange, Timecode, Timeline};

use crate::domain::{Error, check_range, overflow};

pub(in crate::compile) mod chain;
mod pinning;

/// La fenêtre d'une trame, et où la trame y tombe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Single {
    /// L'intervalle à compiler : le bloc de chaîne qui tient l'instant —
    /// le segment entier quand aucun fondu ne le touche (`chain.rs`).
    pub(crate) window: TimeRange,
    /// L'index de la trame voulue dans ce que `window` rend.
    pub(crate) index: i64,
    /// L'instant calé sur la trame qui le contient : celui que la trame
    /// rendue porte.
    pub(crate) at: Timecode,
}

/// La fenêtre à compiler pour la trame de `timeline` à `instant`, et
/// l'index de cette trame dans ce qu'elle rend.
///
/// `instant` est calé sur la trame qui le contient (voir l'en-tête).
///
/// # Errors
///
/// [`Error::RangeOutsideTimeline`] si la trame calée sort de
/// `[0, durée)` — sur une timeline vide, tout instant en sort ;
/// [`Error::RangeOffFrame`] si une borne de la fenêtre, ou celle d'une
/// pièce que la fenêtre monte sans compte entier de trames
/// (`pinning.rs`), ne tombe pas sur une trame — ce dont seule une
/// timeline relue d'un fichier écrit avant SV-266 est capable ;
/// [`Error::TransitionShorterThanAFrame`] pour un fondu dont l'emprise
/// ne se calcule pas ; [`Error::TimeOverflow`] si un calcul sur le temps
/// déborde.
pub(crate) fn at(timeline: &Timeline, instant: Timecode) -> Result<Single, Error> {
    let rate = timeline.settings().frame_rate();
    let duration = timeline.duration();
    let frame = Timecode::from_frames(1, rate).map_err(overflow)?;
    let number = instant.frame_containing(rate).map_err(overflow)?;
    let at = Timecode::from_frames(number, rate).map_err(overflow)?;
    let held = TimeRange::new(at, frame).map_err(overflow)?;
    let outside = || Error::RangeOutsideTimeline {
        range: held,
        duration,
    };
    if at.num() < 0 || duration < held.end() {
        return Err(outside());
    }
    let segments = timeline.segments().map_err(overflow)?;
    let holding = holding(&segments, at).ok_or_else(outside)?;
    // Le bloc de chaîne, et non le segment : une coupe à fondu ouvre un
    // segment au milieu d'un mélange (`chain.rs`). Sans fondu qui touche
    // ce segment, le bloc **est** le segment.
    let chain = chain::Chain::of(timeline, &segments)?;
    let window = chain.block(holding)?;
    // Rejouée ici plutôt que laissée à `compile()` : c'est elle qui
    // garantit que le début de la fenêtre est sur la grille, sans quoi
    // l'index ci-dessous ne compterait pas des trames.
    check_range(window, duration, rate)?;
    pinning::checked(&chain, (&segments, window), rate, duration)?;
    let opening = window.start().frame_containing(rate).map_err(overflow)?;
    // Les deux numéros sont ceux de trames de la même grille, `opening`
    // est positif et le segment contient `at` : la différence est le
    // rang cherché. Saturer le dit sans arithmétique qui panique — et
    // sans passer par `frames_at`, dont le refus `Precision` sort de ce
    // que `overflow()` sait traduire (`domain/overflow.rs`).
    let index = number.saturating_sub(opening);
    Ok(Single { window, index, at })
}

/// Le segment qui contient `at`, entier.
fn holding(segments: &[Segment], at: Timecode) -> Option<TimeRange> {
    segments
        .iter()
        .find(|segment| segment.range.contains(at))
        .map(|segment| segment.range)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::num::NonZeroU32;

    use svarog_timeline::{Clip, FrameRate, IdGen, MediaId, TimelineSettings, TrackKind, fixtures};

    use crate::compile::tests::media::index;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Une timeline d'un seul clip de `frames` trames à la cadence
    /// `rate` : les fixtures du domaine sont toutes à 25 i/s, et c'est la
    /// cadence **fractionnaire** qui met le calage à l'épreuve.
    fn one_clip(rate: FrameRate, frames: i64) -> Result<Timeline, Box<dyn StdError>> {
        let media: MediaId = IdGen::new().fresh()?;
        let index = index(&[(media, "a.mp4", 0)])?;
        let reference = index.media_ref(media).ok_or("média absent de l'index")?;
        let settings = TimelineSettings::new(
            NonZeroU32::new(48_000).ok_or("base nulle")?,
            rate,
            (1920, 1080),
        )?;
        let mut timeline = Timeline::new(settings);
        let track = timeline.add_track(TrackKind::Video, "V1")?;
        let span = TimeRange::new(Timecode::ZERO, Timecode::from_frames(frames, rate)?)?;
        let clip = Clip::new(timeline.fresh()?, &reference, span, Timecode::ZERO)?;
        timeline.add_clip(track, clip)?;
        timeline.check_invariants()?;
        Ok(timeline)
    }

    /// La fenêtre et l'index de la trame à `num/den` s de `timeline`,
    /// écrits « [start, end) index ».
    fn asked(timeline: &Timeline, num: i64, den: u32) -> Result<String, Box<dyn StdError>> {
        let single = at(timeline, Timecode::new(num, den)?)?;
        Ok(format!("{:?} {}", single.window, single.index))
    }

    /// Le refus, ou la fenêtre obtenue.
    fn verdict(timeline: &Timeline, num: i64, den: u32) -> Result<String, Box<dyn StdError>> {
        let instant = Timecode::new(num, den)?;
        Ok(match at(timeline, instant) {
            Ok(single) => format!("acceptée : {:?} {}", single.window, single.index),
            Err(refusal) => refusal.to_string(),
        })
    }

    #[test]
    fn the_window_is_the_whole_segment_whatever_the_instant() -> TestResult {
        // `simple_cut` : deux clips, coupe en 2 s, durée 5 s, 25 i/s.
        let timeline = fixtures::simple_cut()?;
        assert_eq!(asked(&timeline, 0, 1)?, "[0/1, 2/1) 0");
        assert_eq!(asked(&timeline, 1, 1)?, "[0/1, 2/1) 25");
        Ok(())
    }

    #[test]
    fn a_frame_of_the_second_segment_counts_its_index_from_that_segment() -> TestResult {
        let timeline = fixtures::simple_cut()?;
        // 2 s ouvre le second segment : la fenêtre part de là, pas de zéro.
        assert_eq!(asked(&timeline, 2, 1)?, "[2/1, 5/1) 0");
        assert_eq!(asked(&timeline, 3, 1)?, "[2/1, 5/1) 25");
        Ok(())
    }

    #[test]
    fn an_instant_off_the_grid_falls_back_to_the_frame_holding_it() -> TestResult {
        let timeline = fixtures::simple_cut()?;
        // 2,02 s est entre la trame 50, à 2 s, et la 51, à 2,04 s : c'est
        // la trame 50 qu'on regarde. `frames_at` refuserait, l'arrondi au
        // plus proche donnerait 2,04 s.
        assert_eq!(asked(&timeline, 101, 50)?, "[2/1, 5/1) 0");
        assert_eq!(
            at(&timeline, Timecode::new(101, 50)?)?.at,
            Timecode::new(2, 1)?,
            "l'instant calé est celui de la trame, et il revient à l'appelant"
        );
        Ok(())
    }

    #[test]
    fn a_round_second_at_a_fractional_rate_is_aligned_not_refused() -> TestResult {
        // À 30000/1001 i/s, aucune seconde ronde n'est sur la grille : la
        // règle de l'intervalle (`domain/range.rs`) refuse `[2 s, …)`, et
        // un aperçu, lui, cale sur la trame 59 — 59059/30000 s.
        let timeline = one_clip(FrameRate::FPS_29_97, 150)?;
        let single = at(&timeline, Timecode::new(2, 1)?)?;
        assert_eq!(single.at, Timecode::new(59_059, 30_000)?);
        assert_eq!(single.window.start(), Timecode::ZERO);
        assert_eq!(single.index, 59);
        Ok(())
    }

    #[test]
    fn an_instant_outside_the_timeline_is_refused_with_its_frame() -> TestResult {
        let timeline = fixtures::simple_cut()?;
        assert_eq!(
            verdict(&timeline, 5, 1)?,
            "intervalle [5/1, 126/25) hors de la timeline de 5/1 s",
            "la durée elle-même n'a pas de trame"
        );
        assert_eq!(
            verdict(&timeline, -1, 25)?,
            "intervalle [-1/25, 0/1) hors de la timeline de 5/1 s"
        );
        // La dernière trame rendable est `[durée − 1/R, durée)`.
        assert_eq!(verdict(&timeline, 124, 25)?, "acceptée : [2/1, 5/1) 74");
        Ok(())
    }
}
