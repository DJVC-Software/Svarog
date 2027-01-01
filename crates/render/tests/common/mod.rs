//! Ce que les tests de rendu partagent : le ffmpeg du poste, celui que
//! `media` trouve et vérifie ([`FfmpegBinaries::discover`]), un dossier
//! de travail à chaque test, les médias de `just fixtures`, le lancement
//! d'un graphe compilé sur ce ffmpeg-là, les médias et la timeline d'un
//! fondu (`faded.rs`), une toile noire où mesurer un titre (`canvas.rs`),
//! ce qu'on mesure ensuite du
//! fichier rendu (`probe.rs`), le journal du crate relu après coup
//! (`journal.rs`), et — pour l'adaptateur (SV-079) — l'exécuteur sur
//! lequel ses tâches vivent et le puits qui garde sa progression.

// Chaque fichier de `tests/` est un binaire à lui, qui compile ce module
// entier et n'en appelle qu'une part : ce qui sert ailleurs est mort ici.
#![allow(dead_code)]

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use svarog_media::{BinariesError, FfmpegBinaries, MediaIndex};
use svarog_platform::config::Config;
use svarog_render::{Assets, Cancel, FilterGraph, FontIndex, Input, Progress, ProgressSink};

pub mod canvas;
pub mod faded;
pub mod journal;
pub mod multitrack;
pub mod probe;

type TestResult = Result<(), Box<dyn StdError>>;

/// Les médias de `scripts/fixtures.sh` : `FIXTURES_DIR` s'il est posé,
/// sinon `target/fixtures` à la racine du workspace, comme dans `media`.
pub fn fixtures_dir() -> PathBuf {
    std::env::var_os("FIXTURES_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
        PathBuf::from,
    )
}

/// Un exécuteur à plusieurs fils, celui qu'un binaire donnerait à
/// [`FfmpegRenderer`](svarog_render::FfmpegRenderer).
///
/// À plusieurs fils, et non `current_thread` : l'attente d'une
/// `RenderHandle` bloque le fil du test, et la tâche de suivi doit
/// avancer pendant ce temps.
pub fn runtime() -> Result<tokio::runtime::Runtime, Box<dyn StdError>> {
    Ok(tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?)
}

/// Garde chaque bloc de progression reçu, et demande l'arrêt dès qu'un
/// bloc atteint `cancel_at` pour cent, s'il y en a un.
pub struct Recorder {
    seen: Mutex<Vec<Progress>>,
    cancel_at: Option<u8>,
    asked: Arc<AtomicBool>,
}

/// Ce que l'adaptateur interroge entre deux blocs ; [`Recorder`] l'arme.
pub struct Stop(Arc<AtomicBool>);

impl Recorder {
    /// Un puits qui ne demande jamais l'arrêt.
    pub fn watching() -> Self {
        Self::new(None)
    }

    /// Un puits qui demande l'arrêt au premier bloc à `percent` ou plus.
    pub fn cancelling_at(percent: u8) -> Self {
        Self::new(Some(percent))
    }

    fn new(cancel_at: Option<u8>) -> Self {
        Self {
            seen: Mutex::new(Vec::new()),
            cancel_at,
            asked: Arc::new(AtomicBool::new(false)),
        }
    }

    /// L'annulation que ce puits arme.
    pub fn stop(&self) -> Stop {
        Stop(Arc::clone(&self.asked))
    }

    /// Les blocs reçus, dans l'ordre.
    pub fn blocks(&self) -> Vec<Progress> {
        self.seen
            .lock()
            .map(|seen| seen.clone())
            .unwrap_or_default()
    }
}

impl ProgressSink for Recorder {
    fn progress(&self, progress: Progress) {
        // Un verrou empoisonné vient d'un test déjà en échec : rien à
        // ajouter à ce qu'il rapporte.
        if let Ok(mut seen) = self.seen.lock() {
            seen.push(progress);
        }
        let reached = progress
            .percent
            .zip(self.cancel_at)
            .is_some_and(|(percent, at)| percent.value() >= at);
        if reached {
            self.asked.store(true, Ordering::Release);
        }
    }
}

impl Cancel for Stop {
    fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Ce que le compilateur lit : les médias sondés et les polices du
/// poste. Un rendu sans calque texte passe un [`FontIndex::default`], que
/// personne n'interrogera.
pub fn assets<'a>(media: &'a MediaIndex, fonts: &'a FontIndex) -> Assets<'a> {
    Assets {
        media,
        fonts,
        effects: svarog_render::EffectBook::none(),
    }
}

/// `None` : pas de ffmpeg utilisable sur ce poste — absent, trop ancien, ou
/// sans un filtre requis —, ce que le test `test` dit sur stderr.
///
/// `SVAROG_REQUIRE_FFMPEG` posée, le saut devient une **erreur** : un
/// critère d'acceptation qui se mesure sur un vrai ffmpeg ne doit pas
/// rendre `Ok(())` en silence là où l'on croit le mesurer. La recette
/// `test` du justfile la pose — la barrière commence par `just
/// fixtures`, qui exige déjà ffmpeg — et le job `test` de `ci.yml`
/// aussi, qui l'installe sur les trois systèmes.
///
/// Sans elle, le saut n'est pas bruyant pour autant : l'`eprintln!`
/// ci-dessous part dans la sortie que `nextest` capture et n'imprime
/// qu'en échec, et le profil `ci` ne pose pas `success-output`. Un poste
/// nu voit donc un `PASS` muet — c'est la variable, non ce message, qui
/// tient le critère d'acceptation.
pub fn ffmpeg(test: &str) -> Result<Option<FfmpegBinaries>, Box<dyn StdError>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let skipped = match runtime.block_on(FfmpegBinaries::discover(&Config::default())) {
        Ok(binaries) => return Ok(Some(binaries)),
        Err(BinariesError::NotFound { .. }) => "ffmpeg absent".to_owned(),
        // `media` refuserait de toute façon ce ffmpeg au démarrage.
        Err(BinariesError::TooOld { found, required }) => format!("ffmpeg {found} sous {required}"),
        Err(BinariesError::MissingFilter { name }) => format!("filtre {name} absent de ce ffmpeg"),
        Err(other) => return Err(other.into()),
    };
    if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
        return Err(format!("{test} : {skipped}, et SVAROG_REQUIRE_FFMPEG est posée").into());
    }
    eprintln!("{test} : {skipped}, non joué");
    Ok(None)
}

/// Un dossier au test `test`, dans le dossier temporaire du système :
/// aucune dépendance de test, et deux exécutions ne se marchent pas
/// dessus.
pub fn temp_dir(test: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-render-{test}-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Lance `command` et rend son stderr en erreur s'il échoue.
pub fn run(mut command: Command, what: &str) -> TestResult {
    let output = command.stdin(Stdio::null()).output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "{what} : ffmpeg {} :\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    )
    .into())
}

/// Rend `graph` dans `dir` sous le nom `name` : les `-i` d'abord, le
/// graphe par un fichier lu par `-/filter_complex`, ses deux sorties en
/// `-map`, `libx264` au plus rapide, sans `-t` : un graphe trop long doit
/// se voir à la sonde.
///
/// Le graphe passe par un fichier, comme l'adaptateur le fera pour ne pas
/// buter sur la longueur d'une ligne de commande : `-/filter_complex
/// <fichier>`, la forme générale de ffmpeg 7.0 qui lit la valeur d'une
/// option dans un fichier — `-filter_complex_script`, que SV-079 nomme, a
/// été retiré en 8.0 et ffmpeg 9 le refuse (« Unrecognized option »),
/// mesuré par SV-072.
pub fn render(
    binaries: &FfmpegBinaries,
    graph: &FilterGraph,
    dir: &Path,
    name: &str,
) -> Result<PathBuf, Box<dyn StdError>> {
    let encoded = Encoded {
        dir,
        name,
        args: &["-c:v", "libx264", "-preset", "ultrafast"],
        extension: "mp4",
    };
    launch(binaries, graph, encoded)
}

/// Le même lancement, en FFV1 sans perte dans un Matroska.
///
/// Deux rendus se comparent alors **trame par trame** (`framemd5`), sans
/// le bruit d'un encodeur avec pertes : un décalage d'une trame se lit à
/// zéro ou une empreinte différente, sans seuil à croire.
pub fn render_lossless(
    binaries: &FfmpegBinaries,
    graph: &FilterGraph,
    dir: &Path,
    name: &str,
) -> Result<PathBuf, Box<dyn StdError>> {
    let encoded = Encoded {
        dir,
        name,
        args: &["-c:v", "ffv1", "-pix_fmt", "yuv420p", "-c:a", "pcm_s16le"],
        extension: "mkv",
    };
    launch(binaries, graph, encoded)
}

/// Où écrire un rendu de test, et comment l'encoder.
#[derive(Clone, Copy)]
pub struct Encoded<'a> {
    /// Dossier de travail du test.
    pub dir: &'a Path,
    /// Nom du script de filtres et de la sortie, sans extension.
    pub name: &'a str,
    /// Arguments d'encodage, après les deux `-map`.
    pub args: &'a [&'a str],
    /// Extension de la sortie, qui choisit le conteneur.
    pub extension: &'a str,
}

/// Lance ffmpeg sur `graph` et rend le chemin écrit.
pub fn launch(
    binaries: &FfmpegBinaries,
    graph: &FilterGraph,
    encoded: Encoded<'_>,
) -> Result<PathBuf, Box<dyn StdError>> {
    let script = encoded.dir.join(format!("{}.txt", encoded.name));
    fs::write(&script, graph.to_string())?;
    let output = encoded
        .dir
        .join(format!("{}.{}", encoded.name, encoded.extension));
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    for input in &graph.inputs {
        match input {
            Input::File(path) => command.arg("-i").arg(path),
            Input::Still(path) => command.args(["-loop", "1", "-i"]).arg(path),
            Input::Sequence { pattern, sequence } => {
                let rate = format!("{}/{}", sequence.rate.num(), sequence.rate.den());
                command.args(["-framerate", &rate, "-start_number"]);
                command
                    .arg(sequence.first.to_string())
                    .arg("-i")
                    .arg(pattern)
            }
            Input::Lavfi(description) => command.args(["-f", "lavfi", "-i", description]),
        };
    }
    command.arg("-/filter_complex").arg(&script);
    command.args(["-map", &graph.outputs.0.to_string()]);
    command.args(["-map", &graph.outputs.1.to_string()]);
    command.args(encoded.args);
    command.arg(&output);
    run(command, "rendu")?;
    Ok(output)
}

/// L'identifiant `n`, relu de sa forme sérialisée.
///
/// Depuis SV-080, c'est l'appelant qui nomme son rendu, et le champ de
/// [`RenderId`](svarog_render::RenderId) ne s'ouvre qu'à son crate : la
/// seule porte d'entrée est sa relecture serde, celle-là même que le
/// serveur MCP emprunte (`mcp/src/tools/ids.rs`).
pub fn render_id(n: u64) -> Result<svarog_render::RenderId, Box<dyn StdError>> {
    Ok(serde_json::from_str(&n.to_string())?)
}
