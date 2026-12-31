//! Ce qu'une fenêtre montre de la scène : semi-ouverte aux deux bords,
//! trouvée par dichotomie, juste même quand des éléments se chevauchent.

use std::cell::Cell;

use super::*;

/// `[start, end)`, bornes en secondes entières ou en fractions.
fn window(start: (i64, u32), end: (i64, u32)) -> Result<TimeRange, Box<dyn StdError>> {
    let start = Timecode::new(start.0, start.1)?;
    let end = Timecode::new(end.0, end.1)?;
    Ok(TimeRange::new(start, end.checked_sub(start)?)?)
}

fn labels<'a>(blocks: impl Iterator<Item = &'a Block>) -> Vec<&'a str> {
    blocks.map(|block| block.label.as_str()).collect()
}

fn written<'a>(spans: impl Iterator<Item = &'a TimeRange>) -> Vec<String> {
    spans.map(|span| format!("{span:?}")).collect()
}

/// La mutation qu'il tue : la borne basse cherchée sur les débuts, qui
/// écarte un élément commencé avant la fenêtre et fini dedans. Le filtre
/// final, lui, ne se voit pas ici : sur une rangée sans chevauchement, les
/// deux bornes sont déjà exactes.
#[test]
fn the_window_is_half_open_at_both_edges() -> TestResult {
    let scene = test_scene()?;
    let [video, _] = scene.lanes() else {
        return Err(format!("{} pistes", scene.lanes().len()).into());
    };
    // [3, 6) : plan1 finit en 3, plan3 commence en 6 ; les deux fondus
    // mordent sur la fenêtre, l'un par sa fin, l'autre par son début.
    let cut_to_cut = window((3, 1), (6, 1))?;
    assert_eq!(labels(video.clips.within(cut_to_cut)), ["plan2.mp4"]);
    assert_eq!(
        written(video.fades.within(cut_to_cut).map(|fade| &fade.footprint)),
        ["[11/4, 13/4)", "[23/4, 25/4)"]
    );
    // [13/4, 23/4) : le premier fondu finit où elle commence, le second
    // commence où elle finit.
    let between_fades = window((13, 4), (23, 4))?;
    assert_eq!(
        written(
            video
                .fades
                .within(between_fades)
                .map(|fade| &fade.footprint)
        ),
        Vec::<String>::new()
    );
    assert_eq!(labels(video.clips.within(between_fades)), ["plan2.mp4"]);
    Ok(())
}

/// Les mutations qu'il tue : `<` changé en `<=` sur l'une ou l'autre
/// borne, qui cache le marqueur posé sur le début de la fenêtre ou montre
/// celui posé sur sa fin.
#[test]
fn a_marker_on_the_start_of_the_window_shows_and_one_on_its_end_does_not() -> TestResult {
    let page = serde_json::from_str(RICHE_100)?;
    let media = serde_json::from_str(NO_MEDIA)?;
    let scene = Scene::assemble(vec![page], vec![media])?;
    let starting = scene.markers(window((3, 2), (2, 1))?);
    assert_eq!(
        starting
            .iter()
            .map(|pin| pin.label.as_str())
            .collect::<Vec<_>>(),
        ["revue"]
    );
    assert!(scene.markers(window((1, 1), (3, 2))?).is_empty());
    Ok(())
}

/// Un projet ouvert malgré ses violations : un clip de dix secondes qui en
/// couvre deux courts, rendus dans le désordre.
///
/// Les mutations qu'il tue : la dichotomie faite sur la fin de chaque
/// élément et non sur `reach`, qui perd le clip long dès que la fenêtre
/// dépasse les courts ; le tri retiré, qui rend la rangée dans l'ordre du
/// fil ; le filtre final retiré, qui montre les courts dans une fenêtre
/// que seul le long traverse.
#[test]
fn a_long_clip_covering_short_ones_stays_in_every_window_it_crosses() -> TestResult {
    let row = Row::new(vec![
        window((3, 1), (4, 1))?,
        window((0, 1), (10, 1))?,
        window((1, 1), (2, 1))?,
    ]);
    assert_eq!(
        written(row.within(window((5, 1), (6, 1))?)),
        ["[0/1, 10/1)"]
    );
    assert_eq!(
        written(row.within(window((0, 1), (10, 1))?)),
        ["[0/1, 10/1)", "[1/1, 2/1)", "[3/1, 4/1)"]
    );
    Ok(())
}

/// Un élément qui compte chaque lecture de son intervalle.
struct Counted<'a> {
    span: TimeRange,
    reads: &'a Cell<usize>,
}

impl Spanned for Counted<'_> {
    fn span(&self) -> TimeRange {
        self.reads.set(self.reads.get() + 1);
        self.span
    }
}

/// La mutation qu'il tue : la fenêtre trouvée en parcourant la rangée, qui
/// rendrait les mêmes éléments en lisant les 1 024.
///
/// La borne : une dichotomie sur 1 024 éléments en lit 11 (dix moitiés,
/// puis la dernière), et le filtre lit une fois chacun des trois candidats.
#[test]
fn the_window_is_found_by_bisection_not_by_a_walk() -> TestResult {
    let reads = Cell::new(0);
    let mut items = Vec::new();
    for second in 0..1_024 {
        let span = window((second, 1), (second + 1, 1))?;
        items.push(Counted {
            span,
            reads: &reads,
        });
    }
    let row = Row::new(items);
    reads.set(0);
    let shown: Vec<String> = row
        .within(window((500, 1), (503, 1))?)
        .map(|item| format!("{:?}", item.span))
        .collect();
    assert_eq!(
        shown,
        ["[500/1, 501/1)", "[501/1, 502/1)", "[502/1, 503/1)"]
    );
    assert!(reads.get() <= 11 + 3, "{} lectures", reads.get());
    Ok(())
}
