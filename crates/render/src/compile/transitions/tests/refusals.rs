//! Ce que le plan refuse d'un fondu : le matériau qu'il réclame de
//! chaque côté de la coupe — **et de quel côté il manque** —, et la trame
//! sous laquelle il ne se montre plus.
//!
//! Les aides sont celles du module parent : le même verdict lu sur une
//! chaîne, le même `with_incoming` qui repose le fondu après avoir
//! réécrit le clip entrant.

use svarog_timeline::MediaId;

use super::*;

/// La poignée d'un fondu d'une demi-seconde vaut désormais `ceil(6,25)`
/// = **7 trames**, soit `7/25` s de chaque côté de la coupe (SV-284,
/// `compile/transitions/grid.rs`). Avant le calage elle valait
/// `D/2 = 1/4` s, et c'est cette valeur-là que les refus de ce fichier
/// nommaient.
#[test]
fn a_missing_head_handle_is_refused_not_slid() -> TestResult {
    // Source depuis zéro : il n'y a rien avant le point d'entrée, et le
    // mélange en réclame sept vingt-cinquièmes de seconde.
    let timeline = with_incoming(|clip| clip.source = source(0, 1))?;
    assert_eq!(
        verdict(&timeline, None)?,
        "transition en 2/1 s : 7/25 s de source manquante en tête de l'entrant"
    );
    // Un huitième de seconde disponible sur les `7/25` demandés : il en
    // manque `31/200`, et c'est ce que le message dit. **Avant le
    // calage : `1/8` s manquante sur `1/4` demandé.**
    let timeline = with_incoming(|clip| clip.source = source(1, 8))?;
    assert_eq!(
        verdict(&timeline, None)?,
        "transition en 2/1 s : 31/200 s de source manquante en tête de l'entrant"
    );
    // **Le quart exact ne suffit plus**, et c'est le seul écart de
    // comportement que le calage introduit sur un montage déjà posé : la
    // poignée monte jusqu'à une trame, et un entrant qui l'avait tout
    // juste passe de « se rend » à refusé. **Avant : `CrossFade@7/4`.**
    let timeline = with_incoming(|clip| clip.source = source(1, 4))?;
    assert_eq!(
        verdict(&timeline, None)?,
        "transition en 2/1 s : 3/100 s de source manquante en tête de l'entrant"
    );
    // Les `7/25` exacts suffisent : la borne est inclusive.
    let timeline = with_incoming(|clip| clip.source = source(7, 25))?;
    assert_eq!(verdict(&timeline, None)?, "CrossFade@43/25");
    Ok(())
}

/// Trois secondes de source depuis `num / den`.
fn source(num: i64, den: u32) -> TimeRange {
    let Ok(start) = Timecode::new(num, den) else {
        unreachable!("dénominateur non nul")
    };
    let Ok(three) = Timecode::new(3, 1) else {
        unreachable!("dénominateur non nul")
    };
    let Ok(range) = TimeRange::new(start, three) else {
        unreachable!("trois secondes sont une durée positive")
    };
    range
}

#[test]
fn a_missing_tail_handle_is_refused() -> TestResult {
    // Le média du sortant s'arrête exactement à son point de sortie :
    // rien à prendre après la coupe. C'est la direction qu'**aucune**
    // sonde de durée ne voit — mesuré, ffmpeg rend 125 trames et
    // 5.000000 s sans le fondu, code de sortie 0.
    let timeline = fixtures::with_transition()?;
    let [ref outgoing, ref incoming] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    let tight = media(&[
        (outgoing.media, "a.mp4", "2/1"),
        (incoming.media, "b.mp4", "10/1"),
    ])?;
    let verdict = read(planned(&timeline, None, FrameRate::FPS_25, &tight), track);
    assert_eq!(
        verdict,
        "transition en 2/1 s : 7/25 s de source manquante en queue du sortant"
    );
    // Sept vingt-cinquièmes de plus dans le média, et le fondu se monte.
    // **Avant le calage de l'emprise, un quart y suffisait** : la queue
    // vaut désormais `ceil(D/2)` trames (SV-284).
    let room = media(&[
        (outgoing.media, "a.mp4", "57/25"),
        (incoming.media, "b.mp4", "10/1"),
    ])?;
    let verdict = read(planned(&timeline, None, FrameRate::FPS_25, &room), track);
    assert_eq!(verdict, "CrossFade@43/25");
    Ok(())
}

/// Un index où chaque média dure ce qu'on lui dit, muet et sondé
/// 320 × 240 : `index_for` les fige tous à 10 s, et la poignée de queue
/// se mesure contre cette durée-là.
fn media(medias: &[(MediaId, &str, &str)]) -> Result<MediaIndex, Box<dyn StdError>> {
    let digest = "0".repeat(64);
    let mut entries = Vec::with_capacity(medias.len());
    for (id, path, duration) in medias {
        entries.push(format!(
            concat!(
                r#""{id}":{{"path":"{path}","fingerprint":{{"size":1,"head":"{digest}","#,
                r#""tail":"{digest}","duration":"{duration}"}},"info":{{"container":"mov,mp4","#,
                r#""duration":"{duration}","streams":[{{"Video":{{"codec":"h264","#,
                r#""width":320,"height":240,"frame_rate":"25/1","pixel_format":"yuv420p","#,
                r#""color":null}}}}]}},"proxy":null,"imported_at":0}}"#
            ),
            id = serde_json::to_string(id)?,
            path = path,
            digest = digest,
            duration = duration,
        ));
    }
    Ok(serde_json::from_str(&format!(
        r#"{{"entries":{{{}}}}}"#,
        entries.join(",")
    ))?)
}

#[test]
fn a_fade_shorter_than_a_frame_is_refused() -> TestResult {
    let mut timeline = fixtures::with_transition()?;
    faded(&mut timeline, at(1, 50)?)?;
    assert_eq!(
        verdict(&timeline, None)?,
        "transition en 2/1 s : durée sous la trame de 1/25 s"
    );
    // Une trame pile passe : la borne est inclusive, et l'offset suit.
    // **Le refus juge le `D` du domaine, non l'emprise calée** — sinon
    // un fondu d'un centième de seconde se calerait à deux trames et ne
    // serait plus jamais refusé. La demi-emprise d'une trame vaut une
    // demi-trame, que le calage monte à une : l'offset est `49/25` et
    // non plus `99/50` (SV-284).
    let mut timeline = fixtures::with_transition()?;
    faded(&mut timeline, at(1, 25)?)?;
    assert_eq!(verdict(&timeline, None)?, "CrossFade@49/25");
    Ok(())
}

/// Sur une timeline **non gardée**, la fin calée peut sortir de la
/// timeline là où l'emprise du domaine y tenait : le refus change alors
/// de nom, et c'est un écart de comportement de plus que les Écarts de
/// SV-284 donnaient pour unique.
///
/// La preuve arithmétique de ces Écarts — « aucun débordement neuf de
/// l'autre côté » — est conditionnée à `C` sur la grille et à `D` au
/// plus la durée du plus court clip. `Track::unvalidated` n'exige ni
/// l'un ni l'autre : `simple_cut` relue avec une coupe en 1,01 s, un
/// entrant de `1/50` s et un fondu de `1/50` s finit en 1,03 s.
/// L'emprise du domaine `[1,00 ; 1,02)` y tient — ce que le test
/// asserte plutôt que de le supposer — et l'emprise calée
/// `[1,00 ; 1,04)` n'y tient pas.
#[test]
fn a_snapped_reach_can_leave_an_unguarded_timeline() -> TestResult {
    let timeline = shifted_cut()?;
    let cut = at(101, 100)?;
    let track = timeline.tracks().first().ok_or("aucune piste")?;
    let transition = track.transitions().get(&cut).ok_or("fondu absent")?.clone();
    let whole = TimeRange::new(at(0, 1)?, timeline.duration())?;
    assert!(
        covers(whole, transition.footprint(cut)?),
        "l'emprise du domaine tient dans la timeline"
    );
    assert_eq!(
        verdict(&timeline, None)?,
        "transition en 101/100 s : son emprise sort de la timeline",
        "sans le calage, c'est la garde de trame qui aurait parlé"
    );
    Ok(())
}

/// `simple_cut` relue **sans ses règles**, sa coupe descendue en 1,01 s
/// et son entrant réduit à `1/50` s, un `CrossFade` de `1/50` s posé sur
/// la coupe : ni la coupe ni la durée de la timeline ne tombent sur la
/// trame, et c'est le seul chemin par lequel un tel état entre dans le
/// domaine.
fn shifted_cut() -> Result<Timeline, Box<dyn StdError>> {
    let written = serde_json::to_string(&fixtures::simple_cut()?)?;
    let broken = written
        .replace(
            r#""duration":"2/1"},"position":"0/1""#,
            r#""duration":"101/100"},"position":"0/1""#,
        )
        .replace(
            r#""duration":"3/1"},"position":"2/1""#,
            r#""duration":"1/50"},"position":"101/100""#,
        )
        .replace(
            r#""transitions":{}"#,
            r#""transitions":{"101/100":{"kind":"CrossFade","duration":"1/50"}}"#,
        );
    assert_ne!(broken, written, "la géométrie écrite n'a pas été trouvée");
    let timeline = Timeline::try_from(serde_json::from_str::<Unvalidated>(&broken)?)?;
    assert_eq!(timeline.duration(), at(103, 100)?, "la timeline relue");
    Ok(timeline)
}

#[test]
fn the_frame_that_bounds_a_fade_follows_the_timeline_rate() -> TestResult {
    // Le même fondu d'un cinquantième de seconde : refusé à 25 i/s,
    // monté à 50. La garde lit la cadence qu'on lui donne ; que
    // `compile()` lui donne bien celle de la timeline se prouve ailleurs,
    // sur une timeline à 50 i/s (`compile/tests/fades.rs`,
    // `the_frame_rate_of_the_timeline_reaches_the_fade_guard`).
    let mut timeline = fixtures::with_transition()?;
    faded(&mut timeline, at(1, 50)?)?;
    let media = index_for(&timeline)?;
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    let refused = planned(&timeline, None, FrameRate::FPS_25, &media);
    assert_eq!(
        read(refused, track),
        "transition en 2/1 s : durée sous la trame de 1/25 s"
    );
    // À 50 i/s le fondu dure une trame et sa demi-emprise une demie,
    // que le calage monte à une : l'offset descend de `199/100` à
    // `99/50` (SV-284).
    let faster = planned(&timeline, None, FrameRate::new(50, 1)?, &media);
    assert_eq!(read(faster, track), "CrossFade@99/50");
    Ok(())
}

#[test]
fn handles_are_taken_in_source_time_not_timeline_time() -> TestResult {
    // L'entrant joue à 5/2 : les `7/25` s de piste de la poignée lui
    // prennent **7/10** de seconde de source. Depuis 1 s il en a de
    // reste ; depuis 3/8 s il n'en a plus assez, alors qu'un calcul en
    // temps de piste s'en contenterait. 5/2 et non 2 : trois secondes de
    // source à vitesse 2 finiraient à 7/2 s, entre deux trames, que la
    // timeline refuse désormais de poser (SV-266).
    //
    // **Avant le calage de l'emprise (SV-284)** : poignée de `1/4` s,
    // soit `5/8` s de source, et `1/4` s manquante depuis 3/8.
    let timeline = with_incoming(|clip| clip.speed = fast())?;
    assert_eq!(verdict(&timeline, None)?, "CrossFade@43/25");
    let timeline = with_incoming(|clip| {
        clip.speed = fast();
        clip.source = source(3, 8);
    })?;
    assert_eq!(
        verdict(&timeline, None)?,
        "transition en 2/1 s : 13/40 s de source manquante en tête de l'entrant"
    );
    Ok(())
}

#[test]
fn when_both_handles_are_missing_the_tail_is_the_one_named() -> TestResult {
    // Deux manques de **tailles différentes**, pour que le message
    // discrimine : la queue en réclame `7/25` — le média du sortant
    // s'arrête à son point de sortie —, la tête `31/200`. C'est la queue
    // qu'il faut nommer, la seule direction qu'aucune sonde de durée ne
    // voit. Rendre la tête prioritaire écrirait « 31/200 s … en tête ».
    // **Avant le calage de l'emprise : `1/4` et `1/8` (SV-284).**
    let timeline = with_incoming(|clip| clip.source = source(1, 8))?;
    let [ref outgoing, ref incoming] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    let tight = media(&[
        (outgoing.media, "a.mp4", "2/1"),
        (incoming.media, "b.mp4", "10/1"),
    ])?;
    let verdict = read(planned(&timeline, None, FrameRate::FPS_25, &tight), track);
    assert_eq!(
        verdict,
        "transition en 2/1 s : 7/25 s de source manquante en queue du sortant"
    );
    Ok(())
}

/// Deux et demi : la vitesse fractionnaire qui laisse l'entrant finir sur
/// la trame.
fn fast() -> Ratio {
    let Ok(speed) = Ratio::new(5, 2) else {
        unreachable!("dénominateur non nul")
    };
    speed
}
