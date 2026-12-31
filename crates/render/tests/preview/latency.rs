//! « Latence consignée » : ce que l'aperçu coûte, mesuré ici et reporté
//! dans `docs/perf/render.md`.
//!
//! **Le budget de SV-149 n'est asserté par aucune épreuve**, et c'est
//! écrit ici comme dans les écarts du ticket. Les 300 ms de « cache
//! froid < 300 ms depuis proxy » se mesurent par la procédure de
//! `docs/perf/render.md` ; les asserter ferait un test instable sur un
//! runner partagé, et le poste dérive déjà de 2 à 4 % d'une exécution à
//! l'autre. Ce qui est tenu ici, c'est que la mesure existe, qu'elle
//! sorte au journal de l'adaptateur, qu'elle s'écrive dans
//! `target/perf/render-frames.log` — une ligne par appel, la convention
//! de `media/tests/frames.rs` — et qu'elle reste **sous un plafond
//! d'ordre de grandeur** ([`CEILING`], qui est haut, et dont le rustdoc
//! dit pourquoi). Les quatre clauses sont assertées, la troisième en
//! relisant le fichier : une convention que rien ne juge est une
//! promesse, pas une garde.
//!
//! **Les nombres écrits ici ne sont pas ceux du document.** `just check`
//! joue cette épreuve en profil `dev` et en parallèle de toute la
//! suite ; le document la rejoue en `release` avec `--test-threads 1`.
//! Mesuré, la même cellule y coûte 24 fois moins. Le journal des
//! mesures accumule donc deux populations, et seule la seconde se lit.
//!
//! **Deux fixtures du dépôt, et il en faut deux.**
//! `testsrc-1080p-10s.mp4` n'a qu'une image clé, à 0 s : la latence y
//! croît avec l'instant demandé, parce que c'est le décodage depuis
//! cette image clé qui domine, et non le coût d'une trame. Mais une
//! source 1080p ne reçoit **jamais** de proxy sous la politique livrée
//! (`ProxyRule::WhenLargerThan { height: 1080 }`) : la mesurer seule
//! mesurerait le proxy sur une population que le moteur n'écrit pas.
//! `testsrc-4k-5s.mp4` est celle qu'il écrit, et c'est à elle que
//! SV-291 s'adresse — la table 4K de `docs/perf/render.md` sort donc du
//! port, par cette épreuve, et non d'un banc que rien ne permet de
//! rejouer.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use svarog_media::{FfprobeProber, MediaIndex};
use svarog_timeline::{
    Clip, FrameRate, IdGen, MediaId, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
};

use super::common;
use super::proxy::with_proxy;
use super::{FrameScale, Lab, StdError, TestResult, at, imported, one_clip, request};

/// La fixture 1080p du dépôt : celle que `preview/proxy.rs` monte aussi.
pub(crate) const FIXTURE: &str = "testsrc-1080p-10s.mp4";

/// La largeur d'aperçu mesurée : le `small` que SV-149 publie.
const NARROW: u32 = 480;

/// Le plafond au-delà duquel une mesure cesse d'en être une.
///
/// **Ce n'est pas le budget de SV-149**, et il n'en approche pas. Il est
/// haut parce que la même épreuve se joue de deux façons très
/// différentes, et c'est mesuré : la trame 1920 × 1080 à `t = 1 s` coûte
/// **213 ms** sous la procédure du document — profil `release`,
/// `--test-threads 1` — et **5 036 ms** sous `just check`, en `dev` et
/// en parallèle de tout le reste de la suite. Un facteur **24** entre
/// deux manières de lancer le même code. Un premier essai à 5 s est
/// tombé sur cette cellule-là.
///
/// D'où vingt secondes : au-dessus du pire observé en `dev` chargé, et
/// sous les trente du délai du port (`ffmpeg/frame.rs::TIMEOUT`), donc
/// il voit encore l'aperçu qui part décoder bien plus qu'une fenêtre.
/// Il ne voit **rien** d'un doublement, ni d'un triplement. Ce que
/// l'écart de SV-287 dit est exact : le budget de 300 ms n'est tenu par
/// aucune épreuve, seulement par la procédure de `docs/perf/render.md`,
/// et l'automatiser est **SV-295**.
const CEILING: Duration = Duration::from_secs(20);

/// Un banc : une fixture du dépôt, le cadre du projet qui la monte, sa
/// durée, les instants mesurés, et si la pleine résolution en est.
struct Bench {
    fixture: &'static str,
    resolution: (u32, u32),
    seconds: i64,
    instants: &'static [i64],
    /// La 4K ne se mesure qu'en 480 px : sa trame pleine pèse 33 Mio, et
    /// aucun proxy ne la couvre — la cellule n'apprendrait rien que la
    /// ligne 1080p ne dise déjà.
    full: bool,
}

/// Les deux bancs, dans l'ordre où `docs/perf/render.md` les publie.
const BENCHES: [Bench; 2] = [
    Bench {
        fixture: FIXTURE,
        resolution: (1_920, 1_080),
        seconds: 10,
        // La latence croît avec l'instant : trois points la montrent.
        instants: &[1, 5, 9],
        full: true,
    },
    Bench {
        fixture: "testsrc-4k-5s.mp4",
        resolution: (3_840, 2_160),
        seconds: 5,
        instants: &[4],
        full: false,
    },
];

/// La ligne `info` de l'adaptateur porte **l'instant calé** et la
/// latence, une fois par appel et pas deux : une erreur ne se journalise
/// qu'à la frontière, et une mesure non plus.
///
/// L'instant est jugé par sa **valeur**, et le second appel est hors
/// grille : c'est le seul endroit du dossier qui observe l'instant calé
/// sortir de l'adaptateur. Mutation qui tombe ici : journaliser
/// `request.at` plutôt que `wanted.single.at`.
#[test]
fn each_preview_logs_its_aligned_instant_and_its_latency_once() -> TestResult {
    let Some(lab) = Lab::open("trame-journal")? else {
        return Ok(());
    };
    let (index, media) = imported(&lab.binaries, &lab.dir, "25", super::RESOLUTION)?;
    let timeline = one_clip(&index, media, super::RESOLUTION)?;
    let journal = common::journal::Journal::global("svarog_render=info")?;
    // 1 s est sur la grille ; 1,02 s tombe entre la trame 25 et la 26, et
    // la ligne doit porter 1 s pour les deux.
    for instant in [at(25)?, Timecode::new(51, 50)?] {
        lab.frame(request((&timeline, &index), instant, FrameScale::Full))?;
    }
    let lines = journal.lines();
    let logged = common::journal::Journal::lines_with(&lines, "INFO", "trame d'aperçu");
    assert_eq!(
        logged.len(),
        2,
        "une ligne par appel, pas deux : {lines:#?}"
    );
    for line in logged {
        assert!(
            line.contains("at=00:00:01.000"),
            "l'instant calé n'est pas au journal : {line}"
        );
        assert!(
            line.contains("ms=") && line.contains("width=640") && line.contains("height=360"),
            "la mesure et la disposition ne sont pas au journal : {line}"
        );
    }
    Ok(())
}

/// La mesure du document : les deux bancs, leurs instants, pleine
/// résolution puis réduite à 480 px, **et les deux origines** — depuis
/// la source, puis depuis le proxy (SV-287). Les cellules sont
/// entrelacées instant par instant : la dérive du poste frappe alors les
/// deux colonnes pareil, et c'est leur écart qui se lit.
///
/// **La consignation est tenue** : le fichier gagne exactement une ligne
/// par appel, les deux fixtures y sont, et « proxy » y apparaît une fois
/// par cellule réduite — `Full` n'ouvrant jamais un proxy qu'il faudrait
/// agrandir. Sans cette relecture, `record` pouvait n'écrire aucun
/// octet — ou toujours la même ligne — sans qu'un test tombe.
///
/// Mutations qui la font tomber : écrire l'origine en dur ; écrire la
/// fixture en dur (les deux comptes par fixture se confondraient) ;
/// laisser `Full` ouvrir le proxy ; `record` muet ; et une latence
/// d'ordre de grandeur au-dessus, par [`CEILING`].
#[test]
fn the_latency_of_a_preview_is_measured_and_recorded() -> TestResult {
    let Some(lab) = Lab::open("trame-latence")? else {
        return Ok(());
    };
    let before = recorded()?.len();
    for bench in &BENCHES {
        measure(&lab, bench)?;
    }
    let written = recorded()?;
    judge(&written[before.min(written.len())..]);
    Ok(())
}

/// Les appels d'un banc, entrelacés instant par instant, chacun consigné.
fn measure(lab: &Lab, bench: &Bench) -> TestResult {
    let (index, media) = fixture(lab, bench.fixture)?;
    let timeline = clip_of((&index, media), bench.resolution, bench.seconds)?;
    let narrow = FrameScale::Width(NonZeroU32::new(NARROW).ok_or("largeur nulle")?);
    let sizes: &[FrameScale] = if bench.full {
        &[FrameScale::Full, narrow]
    } else {
        &[narrow]
    };
    let proxied = with_proxy(lab, &index, media)?;
    for &seconds in bench.instants {
        for &size in sizes {
            for from in [&index, &proxied] {
                let instant = Timecode::new(seconds, 1)?;
                let started = Instant::now();
                let taken = lab.previewed(request((&timeline, from), instant, size))?;
                let elapsed = started.elapsed();
                let layout = format!("{}x{}", taken.frame.width, taken.frame.height);
                let what = (bench.fixture, layout.as_str(), taken.read.to_string());
                record(what, instant, elapsed)?;
            }
        }
    }
    Ok(())
}

/// Ce que les lignes ajoutées doivent montrer.
///
/// Les comptes sont des **littéraux** : les dériver de `BENCHES`, que le
/// code sous test parcourt, ne garderait rien. Douze lignes pour la
/// 1080p — trois instants × deux dispositions × deux origines —, deux
/// pour la 4K, et une ligne « proxy » par cellule réduite, soit quatre.
fn judge(added: &[String]) {
    assert_eq!(added.len(), 14, "une ligne par appel : {added:#?}");
    for (fixture, lines) in [("testsrc-1080p-10s.mp4", 12), ("testsrc-4k-5s.mp4", 2)] {
        let count = added.iter().filter(|line| line.contains(fixture)).count();
        assert_eq!(count, lines, "{fixture} : {added:#?}");
    }
    let full = added
        .iter()
        .filter(|line| line.contains("1920x1080"))
        .count();
    assert_eq!(full, 6, "pleine résolution : {added:#?}");
    // `Full` n'ouvre jamais le proxy — il l'agrandirait —, donc quatre
    // lignes « proxy » et non sept : une par cellule réduite.
    let from_proxy = added
        .iter()
        .filter(|line| line.contains("\tproxy\t"))
        .count();
    assert_eq!(from_proxy, 4, "depuis proxy : {added:#?}");
}

/// Une ligne par aperçu : opération, fixture, disposition, origine,
/// instant, durée.
///
/// La durée est jugée au passage : au-delà de [`CEILING`], ce n'est plus
/// une mesure mais une régression, et la consigner sans rien dire
/// laisserait la barrière verte.
fn record(what: (&str, &str, String), at: Timecode, elapsed: Duration) -> TestResult {
    let (fixture, layout, from) = what;
    assert!(
        elapsed < CEILING,
        "{fixture} {layout} {from} à {at} : {} ms, au-delà du plafond de {} ms",
        elapsed.as_millis(),
        CEILING.as_millis()
    );
    let dir = target_dir().join("perf");
    fs::create_dir_all(&dir)?;
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_file())?;
    writeln!(
        log,
        "render_frame\t{fixture}\t{layout}\t{from}\t{at}\t{} ms",
        elapsed.as_millis()
    )?;
    Ok(())
}

/// Les lignes déjà consignées ; un fichier absent en vaut zéro.
fn recorded() -> Result<Vec<String>, Box<dyn StdError>> {
    match fs::read_to_string(log_file()) {
        Ok(text) => Ok(text.lines().map(str::to_owned).collect()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.into()),
    }
}

/// Le fichier où les mesures s'accumulent, d'une exécution à l'autre.
fn log_file() -> PathBuf {
    target_dir().join("perf").join("render-frames.log")
}

fn target_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target")
}

/// La fixture `name` du dépôt, sondée dans un index.
///
/// `pub(crate)` : `preview/proxy.rs` monte la même 1080p pour mesurer ce
/// que le proxy change (SV-287).
pub(crate) fn fixture(lab: &Lab, name: &str) -> Result<(MediaIndex, MediaId), Box<dyn StdError>> {
    let file = common::fixtures_dir().join(name);
    if !file.is_file() {
        return Err(format!(
            "fixture absente : {} — lancer `just fixtures`",
            file.display()
        )
        .into());
    }
    let prober = FfprobeProber::new(
        lab.binaries.ffprobe().to_path_buf(),
        Duration::from_secs(30),
    );
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let media = index.import(&prober, &mut ids, &file)?;
    Ok((index, media))
}

/// Un clip unique des `seconds` secondes de `on.1`, dans un cadre
/// `resolution` à 25 i/s : ni coupe, ni trou, ni calque à monter, donc le
/// **plancher** du chemin d'aperçu.
///
/// La durée est écrite par l'appelant et non lue de l'index : un
/// conteneur arrondit, et un clip qui déborderait la source ne serait
/// pas le montage qu'on croit mesurer.
pub(crate) fn clip_of(
    on: (&MediaIndex, MediaId),
    resolution: (u32, u32),
    seconds: i64,
) -> Result<Timeline, Box<dyn StdError>> {
    let (index, media) = on;
    let settings = TimelineSettings::new(
        NonZeroU32::new(48_000).ok_or("base nulle")?,
        FrameRate::FPS_25,
        resolution,
    )?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let reference = index.media_ref(media).ok_or("média absent de l'index")?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(seconds, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &reference, source, Timecode::ZERO)?;
    timeline.add_clip(track, clip)?;
    timeline.check_invariants()?;
    Ok(timeline)
}
