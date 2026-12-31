//! Le chemin d'annulation, éprouvé par ce qui le déclenche, et les deux
//! tables que la commande tient.
//!
//! **Ctrl-C ne se livre pas sur ce poste.** Sous Windows, envoyer un
//! `CTRL_C_EVENT` à un autre processus passe par `GenerateConsoleCtrlEvent`,
//! donc par `unsafe`, que ce dépôt interdit. Ce qui reste hors de portée
//! d'un test est donc l'attente du signal elle-même — `ctrl_c().await` ;
//! tout ce que le guetteur en fait est du code ordinaire, et
//! `engine/tests.rs` l'éprouve sur le moteur d'épreuve.
//!
//! **Ce qui est jugé ici sans rien demander au poste** : le code de sortie
//! de chaque issue — dont le 4 du critère d'acceptation —, et l'annulation
//! d'un rendu entier, de la soumission à l'issue, sur le moteur d'épreuve
//! (`scripted.rs`).
//!
//! **Ce que seul un poste équipé prouve** — qu'un vrai ffmpeg arrêté en
//! route efface sa sortie partielle — est dans `tests/bench.rs`, seul à
//! demander quelque chose au poste.

use std::error::Error as StdError;
use std::path::PathBuf;

use super::*;

mod bench;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le code de sortie de chaque issue, sans rien demander au poste.
///
/// C'est ici que tombe le critère d'acceptation du ticket : `Cancelled`
/// vaut 4. Remplacer ce bras par `Ok(Exit::Success)` fait tomber ce test
/// sur n'importe quel poste — l'épreuve ffmpeg, elle, se tait sur un poste
/// nu et ne garderait rien.
#[test]
fn each_outcome_carries_the_exit_code_of_its_settled_state() -> TestResult {
    assert_eq!(
        settled_exit(Format::Text, Outcome::Cancelled)?,
        Exit::Interrupted
    );
    let refused = settled_exit(
        Format::Text,
        Outcome::Failed(svarog_render::Error::EmptyTimeline),
    );
    let Err(error) = refused else {
        return Err("une issue en échec doit remonter en erreur".into());
    };
    assert!(
        matches!(error, Error::Render { .. }),
        "erreur inattendue : {error}"
    );
    assert_eq!(error.exit(), Exit::Input);
    Ok(())
}

/// Un rendu abouti rend 0 et écrit son résultat.
#[test]
fn a_finished_render_exits_zero() -> TestResult {
    let done = RenderResult {
        path: PathBuf::from("final.mp4"),
        duration: svarog_timeline::Timecode::new(5, 1)?,
        elapsed: Duration::from_millis(1),
    };
    assert_eq!(
        settled_exit(Format::Json, Outcome::Done(done))?,
        Exit::Success
    );
    Ok(())
}

/// L'annulation d'un rendu entier, de la soumission à l'issue, sans
/// ffmpeg : ce que le gestionnaire de signal déclenche, suivi par la
/// boucle de la commande, et le code qui en sort.
#[test]
fn a_cancelled_render_ends_the_wait_and_exits_four() -> TestResult {
    let script = Arc::new(scripted::Script::default());
    let queue = scripted::queue(&script, Vec::new())?;
    let id = queue.submit(scripted::job("annulé.mp4")?);
    drop(queue.cancel(id));
    let settled = follow(&queue, id, &mut Reporter::on_stderr())?;
    assert!(
        matches!(settled, Outcome::Cancelled),
        "issue inattendue : {settled:?}"
    );
    assert_eq!(settled_exit(Format::Text, settled)?, Exit::Interrupted);
    Ok(())
}

/// Un rendu qui aboutit sort de l'attente sur son issue, et la commande la
/// rend telle quelle.
#[test]
fn a_render_that_finishes_ends_the_wait_on_its_result() -> TestResult {
    let script = Arc::new(scripted::Script::default());
    let queue = scripted::queue(&script, Vec::new())?;
    let id = queue.submit(scripted::job("fini.mp4")?);
    script.release();
    let settled = follow(&queue, id, &mut Reporter::on_stderr())?;
    let Outcome::Done(done) = settled else {
        return Err(format!("issue inattendue : {settled:?}").into());
    };
    assert_eq!(done.path, PathBuf::from("fini.mp4"));
    Ok(())
}

/// Les trois noms de `--preset` et la forme que chacun demande au
/// domaine : deux bras intervertis feraient rendre en 4K ce qu'on a
/// demandé en HD.
#[test]
fn each_preset_names_the_shape_the_domain_renders() {
    let named = [
        (Preset::YouTube1080p, OutputPreset::YouTube1080p),
        (Preset::YouTube2160p, OutputPreset::YouTube2160p),
        (Preset::ProResProxy, OutputPreset::ProResProxy),
    ];
    for (asked, shape) in named {
        assert_eq!(preset(asked), shape, "{asked:?}");
    }
}

/// Un bloc à `at` microsecondes, le reste tel que le domaine le rend
/// lorsque ffmpeg n'a rien mesuré.
fn at_micros(at: i64) -> Result<Progress, Box<dyn StdError>> {
    Ok(Progress {
        frame: 0,
        fps: None,
        out_time: svarog_timeline::Timecode::new(at, 1_000_000)?,
        percent: None,
        speed: None,
    })
}

/// La suite des cinq blocs que ffmpeg a réellement écrits sur `simple_cut`
/// — 25 %, 43 %, 72 %, **0 %**, 100 % —, et ce que le filtre en laisse
/// passer. Le quatrième tombe entre les deux clips, sans mesure ; le
/// montrer ferait retomber la barre de 72 % à rien.
///
/// La comptabilité jugée est celle de la production : [`Shown`] retient
/// lui-même ce qu'il a laissé passer, et ôter cette retenue fait tomber ce
/// test.
#[test]
fn a_block_that_does_not_advance_is_not_shown() -> TestResult {
    // Les instants mesurés, en microsecondes.
    let measured = [1_258_667, 2_154_667, 3_605_333, 0, 5_000_000];
    let mut shown = Shown::default();
    let mut passed = Vec::new();
    for at in measured {
        if shown.advanced(at_micros(at)?) {
            passed.push(at);
        }
    }
    assert_eq!(
        passed,
        vec![1_258_667, 2_154_667, 3_605_333, 5_000_000],
        "le bloc sans mesure du milieu a été montré"
    );
    Ok(())
}

#[test]
fn the_first_block_is_always_shown_and_a_repeat_never_is() -> TestResult {
    let first = at_micros(0)?;
    let mut shown = Shown::default();
    assert!(shown.advanced(first), "rien n'a encore été montré");
    assert!(
        !shown.advanced(first),
        "deux interrogations d'un rendu qui n'a pas bougé portent le même bloc"
    );
    assert!(shown.advanced(at_micros(1)?));
    Ok(())
}

#[test]
fn only_a_terminal_state_ends_the_wait() -> TestResult {
    assert!(settled(RenderStatus::Queued).is_none());
    assert!(settled(RenderStatus::Running(None)).is_none());
    assert!(matches!(
        settled(RenderStatus::Cancelled),
        Some(Outcome::Cancelled)
    ));
    assert!(matches!(
        settled(RenderStatus::Failed(svarog_render::Error::EmptyGraph)),
        Some(Outcome::Failed(svarog_render::Error::EmptyGraph))
    ));
    let done = RenderResult {
        path: PathBuf::from("final.mp4"),
        duration: svarog_timeline::Timecode::new(5, 1)?,
        elapsed: Duration::from_millis(1),
    };
    assert!(matches!(
        settled(RenderStatus::Done(done)),
        Some(Outcome::Done(_))
    ));
    Ok(())
}
