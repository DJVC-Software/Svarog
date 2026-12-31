//! Ce que le compilateur refuse, et sous quel nom : un rendu est entier
//! ou refusé, jamais à moitié. Chaque refus tombe avant qu'un nœud ne
//! soit construit.

use super::*;
use crate::Unsupported;

#[test]
fn a_clip_beyond_the_speed_bounds_is_refused_and_names_its_speed() -> TestResult {
    let five = Ratio::new(5, 1)?;
    let timeline = at_speed(5, 1)?;
    let files = Files::of(&timeline)?;
    let refused = compile(&timeline, files.assets(), None, None);
    assert!(
        matches!(refused, Err(Error::SpeedOutOfRange { speed }) if speed == five),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn a_layer_whose_font_is_unknown_is_refused_before_the_graph_is_rendered() -> TestResult {
    let timeline = fixtures::with_text_layers()?;
    let mut files = Files::of(&timeline)?;
    files.fonts = FontIndex::default();
    let refused = compile(&timeline, files.assets(), None, None);
    assert!(
        matches!(refused, Err(Error::FontNotFound { .. })),
        "{refused:?}"
    );
    Ok(())
}

/// `[start, end)` en centièmes de seconde : de quoi écrire une borne
/// entre deux trames.
fn window(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
    let range = TimeRange::new(Timecode::new(start, 100)?, Timecode::new(end - start, 100)?)?;
    Ok(range)
}

#[test]
fn a_window_does_not_short_circuit_the_media_index() -> TestResult {
    // Le refus qu'a remboursé SV-081 tombait à la première instruction
    // de `compile`, sur cette timeline et cet index vide : une fenêtre
    // ne court-circuite plus rien, et c'est le média qui se nomme.
    let timeline = fixtures::multitrack()?;
    let files = Files::on(MediaIndex::default());
    let refused = compile(&timeline, files.assets(), Some(window(0, 100)?), None);
    assert!(
        matches!(refused, Err(Error::UnknownMedia { .. })),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn a_window_outside_the_timeline_is_refused_by_the_compiler_too() -> TestResult {
    // `compile` est publique et rien ne garantit que son appelant soit
    // passé par `RenderJob::new`. Sans ce contrôle, la fenêtre ne donne
    // aucune pièce, donc un `concat=n=0` que `validate()` laisse passer
    // et que seul le lancement de ffmpeg refuserait.
    let timeline = fixtures::simple_cut()?;
    let files = Files::of(&timeline)?;
    let refused = compile(&timeline, files.assets(), Some(window(400, 600)?), None);
    assert_eq!(
        refused.err().map(|error| error.to_string()),
        Some("intervalle [4/1, 6/1) hors de la timeline de 5/1 s".to_owned())
    );
    Ok(())
}

#[test]
fn a_window_off_the_frame_grid_is_refused_and_names_the_frame() -> TestResult {
    // 2,02 s à 25 i/s : entre la trame 50 et la 51. Mesuré, sans ce
    // refus : 49 trames au lieu de 50, et 26 empreintes sur 50 changent.
    let timeline = fixtures::simple_cut()?;
    let files = Files::of(&timeline)?;
    let refused = compile(&timeline, files.assets(), Some(window(202, 400)?), None);
    assert_eq!(
        refused.err().map(|error| error.to_string()),
        Some(
            "intervalle [101/50, 4/1) : 101/50 s ne tombe pas sur une trame de 1/25 s ; \
             la trame précédente commence à 2/1 s"
                .to_owned()
        )
    );
    Ok(())
}

#[test]
fn a_window_whose_end_falls_inside_a_frame_is_refused_too() -> TestResult {
    // La fin ne décale rien, mais elle allonge : mesuré sur ffmpeg 9.0.1,
    // `[2 ; 4,02)` rend 51 trames et 2,040000 s d'image pour 2,020000 s
    // de son. Depuis SV-266 la durée de la timeline est elle-même sur la
    // trame, et l'objection d'origine — « contraindre la fin refuserait
    // la fin de bien des timelines » — est tombée avec elle
    // (`domain/range.rs`).
    let timeline = fixtures::simple_cut()?;
    let files = Files::of(&timeline)?;
    let refused = compile(&timeline, files.assets(), Some(window(200, 402)?), None);
    assert_eq!(
        refused.err().map(|error| error.to_string()),
        Some(
            "intervalle [2/1, 201/50) : 201/50 s ne tombe pas sur une trame de 1/25 s ; \
             la trame précédente commence à 4/1 s"
                .to_owned()
        )
    );
    Ok(())
}

#[test]
fn a_window_that_cuts_a_transition_is_refused_and_the_others_compile() -> TestResult {
    // Coupe en 2 s, fondu d'une demi-seconde : l'emprise est
    // `[1,75 ; 2,25)`. Le rendu entier la monte désormais ; seule une
    // fenêtre qui la **traverse** refuse.
    let timeline = fixtures::with_transition()?;
    let files = Files::of(&timeline)?;
    compile(&timeline, files.assets(), None, None)?.validate()?;
    compile(&timeline, files.assets(), Some(window(300, 500)?), None)?.validate()?;
    // 1,76 s et 1,96 s tombent sur des trames (44 et 49 à 25 i/s) : le
    // refus qui suit est bien celui du fondu, pas celui de la grille.
    let refused = compile(&timeline, files.assets(), Some(window(176, 196)?), None);
    assert!(
        matches!(
            refused,
            Err(Error::Unsupported {
                what: Unsupported::TransitionAcrossWindow
            })
        ),
        "une fenêtre dans le clip sortant, sans la coupe : {refused:?}"
    );
    // SV-081 écrivait « une fenêtre peut réussir là où le rendu entier
    // est refusé » ; l'inverse est vrai depuis ce ticket.
    let graph = compile(&timeline, files.assets(), Some(window(100, 300)?), None)?;
    graph.validate()?;
    Ok(())
}

#[test]
fn an_empty_timeline_is_refused() -> TestResult {
    let timeline = fixtures::large(0)?;
    let files = Files::on(MediaIndex::default());
    let refused = compile(&timeline, files.assets(), None, None);
    assert!(matches!(refused, Err(Error::EmptyTimeline)), "{refused:?}");
    Ok(())
}

#[test]
fn a_clip_whose_media_the_index_does_not_know_is_refused_and_named() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    let [ref first, ref second] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let files = Files::on(index(&[(first.media, "a.mp4", 0)])?);
    let refused = compile(&timeline, files.assets(), None, None);
    assert!(
        matches!(refused, Err(Error::UnknownMedia { id }) if id == second.media),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn a_fade_without_the_source_it_needs_is_refused_and_says_what_is_missing() -> TestResult {
    // Le refus le plus nécessaire du ticket : sans lui, mesuré sur
    // ffmpeg 9.0.1, le rendu sort 125 trames et un conteneur de
    // 5.000000 s — la durée parfaite — **sans le fondu**, en code de
    // sortie 0. Aucune sonde de durée ne le verrait.
    let mut timeline = fixtures::with_transition()?;
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    let [_, ref mut incoming] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    incoming.source = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(3, 1)?)?;
    assert!(timeline.remove_clip(incoming.id).is_some());
    timeline.add_clip(track, incoming.clone())?;
    let fade = svarog_timeline::Transition {
        kind: svarog_timeline::TransitionKind::CrossFade,
        duration: Timecode::new(1, 2)?,
    };
    timeline
        .track_mut(track)
        .ok_or("piste absente")?
        .set_transition(Timecode::new(2, 1)?, fade)?;
    let files = Files::of(&timeline)?;
    let refused = compile(&timeline, files.assets(), None, None);
    assert_eq!(
        refused.err().map(|error| error.to_string()),
        // `7/25` et non `1/4` : la poignée vaut `ceil(D/2)` trames
        // depuis que SV-284 cale l'emprise rendue sur la grille.
        Some("transition en 2/1 s : 7/25 s de source manquante en tête de l'entrant".to_owned())
    );
    Ok(())
}

#[test]
fn the_reference_timeline_of_a_localised_video_is_no_longer_refused() -> TestResult {
    // Vidéo, voix et titres : `multitrack` a tout ce que le jalon a
    // apporté — l'audio des clips et le mélange (SV-074), les calques
    // texte (SV-076). Plus rien n'y est refusé.
    let timeline = fixtures::multitrack()?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    let drawn = graph
        .nodes
        .iter()
        .filter(|node| node.name == "drawtext")
        .count();
    assert_eq!(drawn, 2, "les deux titres de la fixture");
    Ok(())
}
