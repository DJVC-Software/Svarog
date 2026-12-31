//! De quoi rendre un fondu pour de vrai : deux médias `lavfi` écrits sur
//! le disque, sondés dans un index, et la timeline de 5 s qui les monte
//! avec un `CrossFade` sur leur coupe.
//!
//! La géométrie est celle du critère d'acceptation de SV-075 : un clip
//! en `[0, 2)` depuis le début de sa source, un clip en `[2, 5)` qui lit
//! la sienne **depuis 1 s**, et un fondu sur la coupe de 2 s. Le point
//! d'entrée tardif du second n'est pas décoratif : le mélange est à
//! cheval sur la coupe et lui prend `D/2` de source avant ce point-là,
//! que le compilateur refuse de lui inventer.
//!
//! La **forme** et la **durée** du fondu sont des paramètres : le critère
//! du ticket ne vaut que pour la forme qu'on rend, et une durée dont la
//! moitié ne tombe pas sur la trame ne se mesure qu'en la rendant.
//!
//! Les médias sont en 320 × 240 pour une timeline en 640 × 360 : `scale`
//! et `pad` ont à faire, et le pixel central de la sortie tombe dans
//! l'image mise à l'échelle, non dans les bandes noires.
//!
//! **La cadence des sources est un paramètre, et elle l'est depuis
//! SV-289.** Elle était écrite `rate=25` dans les descriptions `lavfi`,
//! c'est-à-dire à la cadence de la timeline — le seul endroit où
//! l'épinglage de `compile/pin.rs` n'a rien à réparer. Un test qui s'y
//! tient mesure donc une chose qui ne peut pas tomber (Écarts de
//! SV-284). Elle se passe maintenant à [`media`], qui nomme ses fichiers
//! d'après elle, et chaque appelant la dit.

use std::error::Error as StdError;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{FilterGraph, FontIndex, compile};
use svarog_timeline::{
    Clip, FrameRate, IdGen, MediaId, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
    Transition,
};

use super::run;

type TestResult = Result<(), Box<dyn StdError>>;

/// Résolution de la timeline : 16:9, quand les médias sont en 4:3.
pub const RESOLUTION: (u32, u32) = (640, 360);

/// Les deux médias du critère : un aplat rouge qui sonne, un aplat vert
/// **muet**. Le silence de l'entrant n'est pas un détail : le niveau lu
/// pendant le mélange est alors le gain du sortant, et rien d'autre.
///
/// Les descriptions ne portent **pas** de cadence : [`media`] l'ajoute,
/// depuis le paramètre que l'appelant lui donne.
pub const COLOURS: [(&str, &str); 2] = [
    (
        "color=c=0xFF0000:size=320x240",
        "sine=frequency=440:sample_rate=48000",
    ),
    (
        "color=c=0x00FF00:size=320x240",
        "anullsrc=r=48000:cl=stereo",
    ),
];

/// Les deux médias du test de fenêtre : deux mires qui bougent, pour que
/// les empreintes sachent tomber.
pub const PATTERNS: [(&str, &str); 2] = [
    (
        "testsrc=size=320x240",
        "sine=frequency=440:sample_rate=48000",
    ),
    (
        "testsrc2=size=320x240",
        "sine=frequency=880:sample_rate=48000",
    ),
];

/// `n / den` secondes.
fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Écrit en `path` 5 s des flux vidéo et audio `lavfi` donnés, l'image à
/// `rate`.
fn media_file(
    binaries: &FfmpegBinaries,
    path: &Path,
    lavfi: (&str, &str),
    rate: FrameRate,
) -> TestResult {
    let (video, audio) = lavfi;
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i"]).arg(format!(
        "{video}:rate={}/{}",
        rate.num().get(),
        rate.den().get()
    ));
    command.args(["-f", "lavfi", "-i"]).arg(audio);
    command.args(["-t", "5", "-c:v", "libx264", "-preset", "ultrafast"]);
    command.args(["-pix_fmt", "yuv420p", "-c:a", "aac"]);
    command.arg(path);
    run(command, "média lavfi")
}

/// Les deux médias `lavfi` écrits dans `dir` à la cadence `rate`, et
/// sondés dans un index.
///
/// **`rate` est dans le nom des fichiers** : deux cadences rendues dans
/// le même dossier ne se recouvrent pas, et une boucle sur les cadences
/// mesure bien autant de sources qu'elle en nomme.
///
/// **La cadence obtenue est relue de la sonde et comparée à celle qu'on
/// a demandée.** C'est la prémisse de toutes les épreuves de cadence, et
/// elle ne se suppose pas : écrire les médias à 25 i/s quoi qu'on
/// demande est exactement le piège dans lequel SV-284 est tombé, et rien
/// d'autre ne le verrait.
///
/// # Errors
///
/// Ce que ffmpeg refuse d'une description `lavfi`, ce que la sonde
/// refuse d'un fichier, et une cadence sondée qui n'est pas celle
/// demandée.
pub fn media(
    binaries: &FfmpegBinaries,
    dir: &Path,
    lavfi: [(&str, &str); 2],
    rate: FrameRate,
) -> Result<(MediaIndex, MediaId, MediaId), Box<dyn StdError>> {
    let tag = format!("{}-{}", rate.num().get(), rate.den().get());
    let (first, second) = (
        dir.join(format!("a-{tag}.mp4")),
        dir.join(format!("b-{tag}.mp4")),
    );
    media_file(binaries, &first, lavfi[0], rate)?;
    media_file(binaries, &second, lavfi[1], rate)?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let first = index.import(&prober, &mut ids, &first)?;
    let second = index.import(&prober, &mut ids, &second)?;
    for media in [first, second] {
        let sondee = index.media_ref(media).and_then(|entry| entry.frame_rate);
        if sondee != Some(rate) {
            return Err(format!("média sondé à {sondee:?}, demandé {rate:?}").into());
        }
    }
    Ok((index, first, second))
}

/// La timeline de 5 s, ses deux clips et le fondu `fade` sur la coupe de
/// 2 s (en-tête du module).
///
/// # Errors
///
/// Ce que le domaine refuse d'un clip ou d'une transition, et
/// [`Error::UnknownMedia`](svarog_render::Error::UnknownMedia) si l'index
/// ne connaît pas l'un des deux médias.
pub fn timeline(
    index: &MediaIndex,
    medias: (MediaId, MediaId),
    fade: Transition,
) -> Result<Timeline, Box<dyn StdError>> {
    let settings = TimelineSettings::new(48_000.try_into()?, FrameRate::FPS_25, RESOLUTION)?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    for (media, source, position) in [
        (medias.0, TimeRange::new(at(0, 1)?, at(2, 1)?)?, at(0, 1)?),
        (medias.1, TimeRange::new(at(1, 1)?, at(3, 1)?)?, at(2, 1)?),
    ] {
        let media = index.media_ref(media).ok_or("média absent de l'index")?;
        let clip = Clip::new(timeline.fresh()?, &media, source, position)?;
        timeline.add_clip(track, clip)?;
    }
    timeline
        .track_mut(track)
        .ok_or("piste absente")?
        .set_transition(at(2, 1)?, fade)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Compile `timeline` sur `window` et rend le graphe validé.
///
/// # Errors
///
/// Ce que le compilateur refuse de la timeline ou de la fenêtre.
pub fn graph_of(
    timeline: &Timeline,
    index: &MediaIndex,
    window: Option<TimeRange>,
) -> Result<FilterGraph, Box<dyn StdError>> {
    let fonts = FontIndex::default();
    let graph = compile(timeline, super::assets(index, &fonts), window, None)?;
    graph.validate()?;
    Ok(graph)
}
