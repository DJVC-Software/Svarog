//! Ce qu'une fenêtre change au plan : d'où l'offset se compte, ce qu'elle
//! refuse, et ce qu'elle ne juge pas.
//!
//! **Toutes les fenêtres d'ici sont demandables.** Elles passent par
//! `check_range` comme dans `compile()` (module parent), qui exige un
//! début sur la trame : à 25 i/s, ni `7/4` s ni `19/10` s n'en sont, et
//! un cas éprouvé sur l'une d'elles garantirait un chemin que personne ne
//! peut atteindre. Depuis SV-266 la **fin** l'est de même. C'est pourquoi
//! les fenêtres affleurantes se prennent sur un fondu de `2/5` s, dont
//! l'emprise `[9/5, 11/5)` a ses **deux** bords sur la grille.

use super::*;

/// L'offset est le début de l'emprise **calée**, ramené au bord de la
/// fenêtre. **Avant SV-284 c'était `C − D/2` : `7/4` sans fenêtre, `3/4`
/// sur `[1, 3)`.** Le calage monte la demi-emprise de 6,25 à 7 trames.
#[test]
fn the_offset_is_the_start_of_the_snapped_reach_counted_from_the_window() -> TestResult {
    let timeline = fixtures::with_transition()?;
    assert_eq!(verdict(&timeline, None)?, "CrossFade@43/25", "sans fenêtre");
    // `[1, 3)` contient l'emprise : l'offset se compte du bord de la
    // fenêtre, `43/25 − 1 = 18/25`.
    assert_eq!(
        verdict(&timeline, Some(quarters(4, 12)?))?,
        "CrossFade@18/25"
    );
    Ok(())
}

#[test]
fn a_window_flush_with_the_footprint_renders_with_a_zero_offset() -> TestResult {
    // Emprise `[9/5, 11/5)`, dont les deux bords tombent sur la trame. La
    // fenêtre commence exactement où l'emprise commence : l'offset tombe
    // à zéro et le fondu se monte quand même. Mesuré sur ffmpeg 9.0.1
    // pour cette fenêtre-ci, `[1,8 ; 3)` : **30 trames** pour 1,2 s
    // demandée, la première au sortant pur, la coupe — trame 5 — au
    // mélange exact `(127, 128, 0)`, la trame 10 à l'entrant pur.
    let timeline = on_the_frame_grid()?;
    assert_eq!(verdict(&timeline, Some(fifths(9, 15)?))?, "CrossFade@0/1");
    // Le cas symétrique, qui tient la borne **droite** de `covers` : la
    // fenêtre finit exactement où l'emprise finit. Rendre cette borne
    // stricte refuserait ce montage-ci.
    assert_eq!(verdict(&timeline, Some(fifths(0, 11)?))?, "CrossFade@9/5");
    Ok(())
}

#[test]
fn a_window_that_cuts_a_footprint_is_refused_by_name() -> TestResult {
    let timeline = fixtures::with_transition()?;
    let refused = "le compilateur ne prend pas encore en charge une transition \
                   coupée par la borne de l'intervalle";
    // `[1,76 ; 3)` — 44 trames — entre dans l'emprise `[7/4, 9/4)` sans
    // la contenir. Mesuré sans ce refus : `offset` négatif, et ffmpeg
    // sort en **0** en rendant moins de trames qu'on n'en a demandé.
    let cutting = TimeRange::new(at(44, 25)?, at(31, 25)?)?;
    assert_eq!(verdict(&timeline, Some(cutting))?, refused);
    // L'autre bord : `[1, 2)` finit **dans** l'emprise, et coupe donc
    // aussi. Ses deux bornes tombent sur la trame, comme `check_range`
    // l'exige des deux depuis SV-266 — `[2 ; 2,5)`, qu'elle éprouvait
    // avant, n'est plus demandable, sa fin valant 62,5 trames.
    assert_eq!(verdict(&timeline, Some(quarters(4, 8)?))?, refused);
    Ok(())
}

#[test]
fn a_fade_the_window_never_reaches_is_not_planned() -> TestResult {
    // Emprise `[9/5, 11/5)`. Les deux fenêtres l'**effleurent** sans la
    // chevaucher, et ce sont les seules bornes de cette sorte qu'un
    // appelant puisse demander. Avant SV-075, l'emprise prise large —
    // `[C − D, C + D)` — refusait ces fenêtres-ci : l'écriture de la
    // convention l'a resserrée de moitié.
    let timeline = on_the_frame_grid()?;
    assert_eq!(verdict(&timeline, Some(fifths(0, 9)?))?, "");
    assert_eq!(verdict(&timeline, Some(fifths(11, 25)?))?, "");
    Ok(())
}

#[test]
fn a_fade_the_window_never_reaches_is_not_judged_either() -> TestResult {
    // Le croisement que rien ne tenait. Un fondu **fautif** — ici plus
    // court qu'une trame — se refuse partout où on le rend ; une fenêtre
    // qui ne l'atteint pas ne le rend pas, donc ne le juge pas. Sans cet
    // ordre, la portée d'un refus dépendait du défaut plutôt que de ce
    // qu'on rend, et deux refus de fondu n'avaient pas la même portée.
    let mut timeline = fixtures::with_transition()?;
    faded(&mut timeline, at(1, 50)?)?;
    assert_eq!(
        verdict(&timeline, None)?,
        "transition en 2/1 s : durée sous la trame de 1/25 s",
        "sur le rendu entier, le fondu est jugé"
    );
    // Emprise `[199/100, 201/100)` : `[0, 1)` ne la touche pas.
    assert_eq!(verdict(&timeline, Some(quarters(0, 4)?))?, "");
    // `[3, 5)` non plus, de l'autre côté.
    assert_eq!(verdict(&timeline, Some(quarters(12, 20)?))?, "");
    Ok(())
}

#[test]
fn the_whole_timeline_taken_as_a_window_plans_the_same_thing() -> TestResult {
    // `[0, 5)` est un intervalle comme un autre : sans fenêtre, c'est lui
    // que `window::rendered` rend, et le fondu s'y juge pareil.
    let timeline = fixtures::with_transition()?;
    let whole = TimeRange::new(at(0, 1)?, at(5, 1)?)?;
    assert_eq!(verdict(&timeline, None)?, verdict(&timeline, Some(whole))?);
    Ok(())
}
