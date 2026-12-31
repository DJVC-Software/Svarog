//! Le journal du crate sous `RUST_LOG=svarog_media=debug` (SV-065) : une
//! ligne `debug` par processus lancé, avec sa ligne de commande complète, à
//! coller telle quelle dans un terminal ; le code de sortie et la durée à
//! la fin ; les dernières lignes de stderr en `warn` quand le processus
//! échoue ; le span de l'opération devant chaque ligne, avec le chemin,
//! l'identifiant et la durée — et jamais le contenu d'un fichier, même
//! quand ffmpeg rend une trame entière sur stdout.
//!
//! L'abonné est posé sur le fil du test, avec le filtre du critère, et
//! relu ligne à ligne (`capture.rs`). L'import passe par `MediaService` et
//! les vrais adaptateurs (`bench.rs`), sur une copie de fixture dont le nom
//! porte un blanc : la citation est exigée sur tout poste, pas seulement là
//! où le chemin porte une barre oblique inverse. Le rejeu se prouve avec
//! `sh` quand le poste en a un.
//!
//! La détection des binaires n'est pas une opération sur un média, mais
//! elle lance trois processus : ils laissent les mêmes lignes.
//!
//! Sans `ffmpeg` sur le poste, il n'y a rien à lancer et les tests rendent
//! `Ok(())` ; sans fixtures, ils échouent en disant quoi lancer.

use std::error::Error as StdError;
use std::io;
use std::path::PathBuf;
use std::process;

use svarog_media::{BinariesError, FfmpegBinaries, FrameSize};
use svarog_platform::config::Config;
use svarog_timeline::Timecode;
use tracing_subscriber::EnvFilter;

use self::bench::{Bench, bench, quoted, shell_installed};
use self::capture::{Journal, command_of, lines_with};

mod bench;
mod capture;

type TestResult = Result<(), Box<dyn StdError>>;

/// Au-delà, une ligne charrie autre chose qu'une ligne de commande, un
/// code de sortie ou cinquante lignes de stderr.
const LINE_LIMIT: usize = 4096;

/// L'import de la 720p sans son, puis une trame sur son proxy, sous le
/// journal capturé : sonde, proxy, vignette à l'import ; sonde du proxy et
/// extraction pour la trame : cinq processus.
struct Captured {
    bench: Bench,
    /// Le fichier importé, dont le nom porte un blanc.
    clip: PathBuf,
    /// Ce que le journal a écrit.
    lines: Vec<String>,
}

/// `None` : pas de ffmpeg sur ce poste.
fn captured_import(test: &str) -> Result<Option<Captured>, Box<dyn StdError>> {
    let Some(mut bench) = bench(test)? else {
        return Ok(None);
    };
    let clip = bench.copy("testsrc-720p-noaudio-5s.mp4", "mon clip.mp4")?;
    let (imported, lines) = Journal::capture(|| -> TestResult {
        let report = bench.service.import(&mut bench.ids, &clip)?;
        // Une trame sur le proxy : ffmpeg rend 2 Mio sur stdout, le
        // journal n'en montre rien.
        bench
            .service
            .frame_at(report.id, Timecode::new(1, 1)?, FrameSize::Proxy)?;
        Ok(())
    });
    imported?;
    Ok(Some(Captured { bench, clip, lines }))
}

fn assert_lines_short(lines: &[String]) {
    for line in lines {
        assert!(line.len() <= LINE_LIMIT, "{} octets : {line}", line.len());
    }
}

#[test]
fn each_process_leaves_its_command_line_then_its_exit_status_and_duration() -> TestResult {
    let Some(Captured { bench, clip, lines }) = captured_import("processes")? else {
        return Ok(());
    };
    assert_lines_short(&lines);
    let launched = lines_with(&lines, "processus lancé");
    let finished = lines_with(&lines, "processus terminé");
    assert_eq!(launched.len(), 5, "{lines:#?}");
    assert_eq!(finished.len(), 5, "{lines:#?}");
    let quoted_clip = quoted(&clip)?;
    let probe = command_of(launched[0]).ok_or("pas de ligne de commande")?;
    assert!(launched[0].contains("DEBUG"), "{}", launched[0]);
    assert!(probe.starts_with("ffprobe "), "{probe}");
    assert!(probe.ends_with(&quoted_clip), "{probe}");
    for line in &launched[1..3] {
        let command = command_of(line).ok_or("pas de ligne de commande")?;
        assert!(command.starts_with("ffmpeg "), "{command}");
        assert!(command.contains(&quoted_clip), "{command}");
    }
    for line in &finished {
        assert!(
            line.contains("status=exit code: 0") || line.contains("status=exit status: 0"),
            "{line}"
        );
        assert!(line.contains("duration_ms="), "{line}");
    }
    bench.cleanup()?;
    Ok(())
}

#[test]
fn the_command_line_replays_as_it_is_in_a_shell() -> TestResult {
    if !shell_installed() {
        return Ok(());
    }
    let Some(Captured { bench, lines, .. }) = captured_import("replay")? else {
        return Ok(());
    };
    let launched = lines_with(&lines, "processus lancé");
    let probe = command_of(launched[0]).ok_or("pas de ligne de commande")?;
    let replay = process::Command::new("sh").args(["-c", probe]).output()?;
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stderr)
    );
    assert!(String::from_utf8_lossy(&replay.stdout).contains("\"streams\""));
    bench.cleanup()?;
    Ok(())
}

#[test]
fn the_operation_span_carries_the_path_the_media_id_and_the_duration() -> TestResult {
    let Some(Captured { bench, clip, lines }) = captured_import("spans")? else {
        return Ok(());
    };
    // L'identifiant dès qu'il est connu : sur le proxy, pas sur la sonde.
    let import = format!("import{{path={}", clip.display());
    let proxied = lines_with(&lines, "write_proxy{");
    assert!(!proxied.is_empty(), "{lines:#?}");
    for line in &proxied {
        assert!(line.contains(&import), "{line}");
        assert!(line.contains("media_id=MediaId(0)}:write_proxy{"), "{line}");
    }
    // La durée à la clôture, sur le span de l'opération.
    let closed = lines_with(&lines, "opération terminée");
    assert!(
        closed
            .iter()
            .any(|line| line.contains("import{") && line.contains("duration_ms=")),
        "{closed:#?}"
    );
    assert!(
        closed
            .iter()
            .any(|line| line.contains("frame_at{") && line.contains("size=Proxy")),
        "{closed:#?}"
    );
    // L'adaptateur s'emboîte dans le service, sous un autre nom.
    assert!(
        closed
            .iter()
            .any(|line| line.contains("}:extract_frame{") && line.contains("duration_ms=")),
        "{closed:#?}"
    );
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_failed_process_leaves_its_last_stderr_lines_as_a_warning() -> TestResult {
    let Some(mut bench) = bench("failure")? else {
        return Ok(());
    };
    let corrupt = bench.copy("corrupt.mp4", "tronqué.mp4")?;
    let (result, lines) = Journal::capture(|| bench.service.import(&mut bench.ids, &corrupt));
    assert!(result.is_err(), "{result:?}");
    assert_lines_short(&lines);
    let warned = lines_with(&lines, "processus en échec");
    assert_eq!(warned.len(), 1, "{lines:#?}");
    assert!(warned[0].contains("WARN"), "{}", warned[0]);
    assert!(warned[0].contains("moov atom not found"), "{}", warned[0]);
    assert!(warned[0].contains(&quoted(&corrupt)?), "{}", warned[0]);
    assert!(warned[0].contains("import{"), "{}", warned[0]);
    let failed = lines_with(&lines, "opération en échec");
    assert!(
        failed.iter().any(|line| line.contains("probe{")),
        "{lines:#?}"
    );
    assert!(
        failed.iter().any(|line| line.contains("import{")),
        "{lines:#?}"
    );
    bench.cleanup()?;
    Ok(())
}

#[test]
fn the_binaries_detection_leaves_one_line_per_process() -> TestResult {
    let (found, lines) = Journal::capture(|| -> Result<_, Box<dyn StdError>> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        Ok(runtime.block_on(FfmpegBinaries::discover(&Config::default())))
    });
    match found? {
        Ok(_) => {}
        // Sans ffmpeg, ou sous la version minimale, la détection s'arrête
        // avant le troisième lancement.
        Err(BinariesError::NotFound { .. } | BinariesError::TooOld { .. }) => return Ok(()),
        Err(other) => return Err(other.into()),
    }
    assert_lines_short(&lines);
    let launched = lines_with(&lines, "processus lancé");
    assert_eq!(launched.len(), 3, "{lines:#?}");
    assert_eq!(
        lines_with(&lines, "processus terminé").len(),
        3,
        "{lines:#?}"
    );
    for (line, option) in launched.iter().zip(["-version", "-filters", "-encoders"]) {
        let command = command_of(line).ok_or("pas de ligne de commande")?;
        assert!(command.ends_with(option), "{command}");
    }
    Ok(())
}

// `RUST_LOG=svarog_media=debug cargo nextest run -p svarog-media --test journal
// --run-ignored ignored-only --no-capture` : le journal sur stderr, tel
// qu'un binaire le montre, sur l'import de la fixture 4K puis une trame.
#[test]
#[ignore = "démonstration : écrit le journal sur stderr, sous RUST_LOG"]
fn shows_the_journal_on_stderr() -> TestResult {
    let Some(mut bench) = bench("stderr")? else {
        return Ok(());
    };
    let clip = bench.copy("testsrc-4k-5s.mp4", "mon clip.mp4")?;
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .with_ansi(false)
        .with_writer(io::stderr)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let report = bench.service.import(&mut bench.ids, &clip)?;
    bench
        .service
        .frame_at(report.id, Timecode::new(1, 1)?, FrameSize::Proxy)?;
    bench.cleanup()?;
    Ok(())
}
