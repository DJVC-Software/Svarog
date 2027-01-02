//! Ce qu'une durée de fondu coûte au **compte de trames**, rejoué durée
//! par durée.
//!
//! SV-266 a d'abord écrit qu'une demi-emprise d'un nombre impair de
//! demi-trames coûtait une trame par branche — « 127 rendues pour 126
//! avec `D = 1/25` s » — et SV-284 a été ouvert là-dessus. **La mesure
//! était fausse** : ces nombres sont les triplets de pixels de
//! `tests/transitions.rs` (`BLEND`, `(127, 128, 0)`) lus comme des
//! comptes de trames, et « 137,5 trames » n'est d'ailleurs pas un compte.
//! Le code livré ne perd aucune trame sur cette géométrie.
//!
//! Ce fichier est ce qui empêche le chiffre de revenir : il rend la
//! fixture de `tests/transitions.rs` — timeline de 5 s, coupe à 2 s, 125
//! trames — pour des durées paires, impaires et à demi-trame, et compte.
//!
//! **Et il a lui-même été un test qui ne pouvait pas échouer** sur ce
//! qu'il prétendait garder. Ses deux médias sont écrits `rate=25`, la
//! cadence de sa propre timeline ; or l'épinglage de `compile/pin.rs` ne
//! répare que ce que `fps=` rate d'une source d'une **autre** cadence.
//! Il mesurait donc l'exception de `pin.rs` au seul endroit où elle ne
//! coûte rien, et c'est de là que SV-284 avait tiré son « il n'y a pas
//! de trame perdue à récupérer ». Rejoué à 12 i/s, la même géométrie
//! rendait 126 trames pour `D = 1 s` et 124 pour `D = 3/25 s` :
//! [`an_unpinned_fade_piece_miscounts_on_a_source_of_another_cadence`]
//! est ce qui manquait, et `compile/transitions/grid.rs` ce qui ferme.
//!
//! Les deux tests restent tous les deux : celui-ci tient la cadence de
//! la timeline, l'autre l'écarte exprès. Aucune des cinq durées de
//! [`DURATIONS`] ne tombe sans le calage — c'est précisément pourquoi
//! l'autre existe.

use std::fs;

use svarog_media::{FfmpegBinaries, MediaIndex};
use svarog_timeline::{
    Clip, FrameRate, MediaId, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
    Transition,
};

use super::common;
use super::common::faded::{COLOURS, RESOLUTION, graph_of, media, timeline};
use super::{TestResult, at, cross, probe};

/// Les trames que la fixture occupe : 5 s à 25 i/s, quelle que soit la
/// durée du fondu — un fondu ne change pas la durée d'un montage.
const WHOLE: usize = 125;

/// Les durées de fondu rendues, en `num/den` de seconde : une trame,
/// deux, trois, la demi-seconde et la seconde et demie — soit un nombre
/// impair de trames, un pair, et deux comptes à **demi-trame**, les deux
/// durées usuelles du dépôt.
const DURATIONS: [(i64, u32); 5] = [(1, 25), (2, 25), (3, 25), (1, 2), (3, 2)];

/// Les quatre durées dont le **compte dérivait** sur une source d'une
/// autre cadence : trois trames, six trames et quart, vingt-cinq et
/// trente-sept et demie de demi-emprise — ces deux dernières étant des
/// durées parfaitement ordinaires, `1 s` et `3/2 s`.
///
/// **Ce n'est pas la liste des demi-emprises hors grille**, et le nom
/// qu'elle portait — `OFF_GRID_HALVES` — le laissait croire : `1/25` et
/// `1/2 s` ont elles aussi leur moitié hors de la trame, et ne
/// dérivaient sur aucune des quatre cadences mesurées. La demi-emprise
/// hors grille est la **condition** du défaut, non sa conséquence ; la
/// table des huit durées × quatre cadences est à l'en-tête de
/// `compile/transitions/grid.rs`, et c'est elle qui dit lesquelles
/// comptaient faux.
const DRIFTING_DURATIONS: [(i64, u32); 4] = [(3, 25), (1, 4), (1, 1), (3, 2)];

/// Les cadences de source du test de cadence, toutes **différentes** de
/// celle de la timeline : plus dense, moins dense, et fractionnaire.
///
/// Elles ne sont écrites qu'ici : `faded::media` en dérive la
/// description `lavfi` et le nom du fichier, et la prémisse les compare
/// à la cadence de la timeline plutôt que de la recopier.
fn source_cadences() -> Result<[FrameRate; 3], Box<dyn std::error::Error>> {
    Ok([
        FrameRate::new(12, 1)?,
        FrameRate::new(30, 1)?,
        FrameRate::FPS_29_97,
    ])
}

/// Aucune durée de fondu ne change le compte de trames du montage.
///
/// La géométrie est celle de `tests/transitions.rs`, dont l'en-tête
/// mesure le centrage du mélange ; ici seul le **compte** est en cause,
/// et il est le même pour les cinq durées.
#[test]
fn no_fade_duration_costs_the_render_a_frame() -> TestResult {
    let Some(binaries) = common::ffmpeg("durées de fondu, comptes")? else {
        return Ok(());
    };
    let dir = common::temp_dir("transitions-counts")?;
    // Les médias une fois pour toutes : seule la durée du fondu change
    // d'une itération à l'autre.
    let (index, first, second) = media(&binaries, &dir, COLOURS, FrameRate::FPS_25)?;
    for duration in DURATIONS {
        counted(&binaries, &index, (first, second), duration)?;
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Rend la fixture avec un `CrossFade` de `duration` et compte ses
/// trames.
fn counted(
    binaries: &FfmpegBinaries,
    index: &MediaIndex,
    medias: (MediaId, MediaId),
    duration: (i64, u32),
) -> TestResult {
    let (num, den) = duration;
    let timeline = timeline(index, medias, cross(num, den)?)?;
    assert_eq!(timeline.duration(), at(5, 1)?, "{num}/{den}");
    let graph = graph_of(&timeline, index, None)?;
    let dir = common::temp_dir(&format!("counts-{num}-{den}"))?;
    let file = common::render(binaries, &graph, &dir, "fade")?;
    let frames = probe::frame_count(binaries, &file)?;
    let container = probe::container_duration(binaries, &file)?;
    eprintln!("D = {num}/{den} s : {frames} trames, {container:?} s");
    assert_eq!(frames, WHOLE, "D = {num}/{den} s : le compte de trames");
    assert_eq!(container, at(5, 1)?, "D = {num}/{den} s : la durée");
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Une piste vidéo pavée de `montage.0` : deux suites de pièces
/// séparées par un `CrossFade` de `montage.1` posé sur leur coupe.
///
/// Une pièce est un trou quand son `gap` est vrai, un clip du même
/// média sinon, chacun lisant sa source une seconde plus loin que le
/// précédent — assez de marge, sur un média de 5 s, pour la poignée que
/// le fondu prend de chaque côté de la coupe.
fn across_a_cut(
    index: &MediaIndex,
    media: MediaId,
    montage: (&[&[(bool, i64)]], &Transition),
) -> Result<Timeline, Box<dyn std::error::Error>> {
    let settings = TimelineSettings::new(48_000.try_into()?, FrameRate::FPS_25, RESOLUTION)?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("média absent de l'index")?;
    let (mut position, mut source_at, mut cuts) = (Timecode::ZERO, 0, Vec::new());
    for (rank, run) in montage.0.iter().enumerate() {
        if rank > 0 {
            cuts.push(position);
        }
        for &(gap, frames) in *run {
            let span = Timecode::from_frames(frames, FrameRate::FPS_25)?;
            if gap {
                position = position.checked_add(span)?;
                continue;
            }
            source_at += 1;
            let source = TimeRange::new(Timecode::new(source_at, 1)?, span)?;
            let clip = Clip::new(timeline.fresh()?, &media, source, position)?;
            timeline.add_clip(track, clip.clone())?;
            position = clip.timeline_range()?.end();
        }
    }
    let track = timeline.track_mut(track).ok_or("piste absente")?;
    for cut in cuts {
        track.set_transition(cut, montage.1.clone())?;
    }
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Le compte de trames et la durée du **flux vidéo** de `timeline`
/// rendue, sous le nom `name`.
///
/// Le flux vidéo, non le conteneur : celui-ci vaut le `max` de ses flux,
/// et le silence de la sortie audio dure déjà la timeline entière
/// (`compile/silence.rs`) — il lit la bonne durée même quand l'image est
/// trop courte.
fn image_of(
    binaries: &FfmpegBinaries,
    index: &MediaIndex,
    timeline: &Timeline,
    name: &str,
) -> Result<(usize, Timecode), Box<dyn std::error::Error>> {
    let graph = graph_of(timeline, index, None)?;
    let dir = common::temp_dir(name)?;
    let file = common::render(binaries, &graph, &dir, "fondu")?;
    let measured = (
        probe::frame_count(binaries, &file)?,
        probe::video_duration(binaries, &file)?,
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(measured)
}

/// Une pièce d'une trame au milieu d'une suite que le fondu touche ne
/// coûte plus rien : le montage rend les cinquante trames qu'il occupe.
///
/// La coupe est à 1,04 s et la poignée d'une trame de chaque côté tombe
/// sur la grille : les pièces élargies gardent donc leur épinglage
/// (`compile/pin.rs`), et ce qui se mesure ici est le nœud seul.
/// **Mesuré à 26 trames et 1,040000 s avant SV-283**, pour les
/// cinquante trames que le montage occupe : la moitié perdue.
#[test]
fn a_one_frame_piece_inside_a_faded_run_renders_every_frame() -> TestResult {
    let Some(binaries) = common::ffmpeg("pièce d'une trame et fondu")? else {
        return Ok(());
    };
    let dir = common::temp_dir("transitions-one-frame")?;
    let (index, first, _) = media(&binaries, &dir, COLOURS, FrameRate::FPS_25)?;
    let runs: [&[(bool, i64)]; 2] = [
        &[(true, 1), (false, 12), (true, 1), (false, 12)],
        &[(false, 24)],
    ];
    let timeline = across_a_cut(&index, first, (&runs, &cross(2, 25)?))?;
    assert_eq!(timeline.duration(), at(2, 1)?, "le montage occupe 2 s");
    let (frames, video) = image_of(&binaries, &index, &timeline, "one-frame-fade")?;
    assert_eq!(frames, 50, "26 avant SV-283");
    assert_eq!(video, at(2, 1)?, "2,000000 s d'image ; 1,040000 avant");
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Et devant un fondu la collision ne se perdait pas, elle
/// **s'ajoutait** : le même défaut, dans l'autre sens.
///
/// Le fondu dure cinq trames et sa demi-emprise deux et demie —
/// ~~les pièces élargies ne valent alors aucun compte entier et
/// `compile/pin.rs` les laisse **non épinglées** (SV-284) ; le nœud
/// n'est donc gardé par rien, et c'est voulu~~. **SV-284 a fermé cette
/// raison** : `grid.rs` monte l'emprise `[0,42 ; 0,62)` à
/// `[0,40 ; 0,64)`, les deux poignées valent trois trames pleines, les
/// deux pièces en valent quinze, et elles sont épinglées comme les
/// autres. Ce que ce test garde n'est donc plus un cas non épinglé mais
/// le nœud de `concat.rs` lui-même, sur une suite qu'un fondu ferme. Ce
/// qui reste hors épinglage — et interdit de conditionner le nœud à
/// `pin.rs` — est la timeline relue d'un fichier antérieur à
/// SV-266 (SV-286). **Mesuré à 26 trames et 1,040000 s avant SV-283**,
/// pour les 25 trames que le montage occupe.
#[test]
fn a_one_frame_piece_before_a_fade_does_not_lengthen_the_montage() -> TestResult {
    let Some(binaries) = common::ffmpeg("pièce d'une trame devant un fondu")? else {
        return Ok(());
    };
    let dir = common::temp_dir("transitions-one-frame-before")?;
    let (index, first, _) = media(&binaries, &dir, COLOURS, FrameRate::FPS_25)?;
    let runs: [&[(bool, i64)]; 2] = [&[(true, 1), (false, 12)], &[(false, 12)]];
    let timeline = across_a_cut(&index, first, (&runs, &cross(1, 5)?))?;
    assert_eq!(timeline.duration(), at(1, 1)?, "le montage occupe 1 s");
    let (frames, video) = image_of(&binaries, &index, &timeline, "one-frame-before")?;
    assert_eq!(frames, 25, "26 avant SV-283");
    assert_eq!(video, at(1, 1)?, "1,000000 s d'image ; 1,040000 avant");
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Une pièce qu'une poignée de fondu élargit d'un nombre fractionnaire
/// de trames coûtait une trame au montage — sur une source dont la
/// cadence n'est pas celle de la timeline, et sur elle seule.
///
/// **Mesuré avant SV-284**, les deux médias à 12 i/s, sur la géométrie
/// de `tests/common/faded.rs` et ses 125 trames : `D = 1 s` et
/// `D = 3/2 s` rendaient **126 trames et 5,040000 s**, `D = 3/25 s` et
/// `D = 1/4 s` **124 et 4,960000 s**. Les quatre ont en commun une
/// demi-emprise hors grille, que `compile/pin.rs` laissait donc non
/// épinglée ; `compile/transitions/grid.rs` cale désormais l'emprise
/// rendue, et les quatre rendent les 125 trames du montage.
///
/// `D = 1 s` n'est pas un cas de bord : vingt-cinq trames pleines, sur
/// la grille, sur une timeline irréprochable.
///
/// **La cadence des médias est la prémisse de ce test**, et il la
/// vérifie plutôt que de la supposer : écrite à celle de la timeline —
/// ce que fait [`no_fade_duration_costs_the_render_a_frame`] —, la
/// mesure rend 125 avant comme après le calage, et ce test cesserait
/// d'asserter quoi que ce soit.
#[test]
fn an_unpinned_fade_piece_miscounts_on_a_source_of_another_cadence() -> TestResult {
    let Some(binaries) = common::ffmpeg("fondu sur une source d'une autre cadence")? else {
        return Ok(());
    };
    let dir = common::temp_dir("transitions-cadence")?;
    for cadence in source_cadences()? {
        let (index, first, second) = media(&binaries, &dir, COLOURS, cadence)?;
        for (num, den) in DRIFTING_DURATIONS {
            let timeline = timeline(&index, (first, second), cross(num, den)?)?;
            assert_ne!(
                cadence,
                timeline.settings().frame_rate(),
                "prémisse perdue : les médias ont la cadence de la timeline"
            );
            let (frames, video) = image_of(&binaries, &index, &timeline, "cadence")?;
            eprintln!("D = {num}/{den} s, source à {cadence:?} : {frames} trames, {video:?} s");
            assert_eq!(frames, WHOLE, "D = {num}/{den} s à {cadence:?} : le compte");
            assert_eq!(
                video,
                at(5, 1)?,
                "D = {num}/{den} s à {cadence:?} : la durée"
            );
        }
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
