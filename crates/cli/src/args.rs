//! Ce que `svarog` accepte sur sa ligne de commande, et ce qui se décide
//! avant d'exécuter : l'aide, la version et un refus s'arrêtent ici.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand, ValueEnum};
use svarog_platform::log::LogConfig;

use crate::error::Error;
use crate::report::{Format, Journal, report};

/// Moteur de montage vidéo sans agent dans la boucle : lots, scripts, CI
// `bin_name` : l'usage dit `svarog` sur les trois OS, pas `svarog.exe` sous
// Windows. Sans sous-commande, clap afficherait l'aide entière en guise
// d'erreur ; un refus d'une ligne se lit sous `--json`, l'aide non.
#[derive(Debug, Parser)]
#[command(
    name = "svarog",
    bin_name = "svarog",
    version,
    arg_required_else_help = false
)]
pub struct Cli {
    /// Sortie machine : un objet JSON par ligne sur stdout, erreurs en JSON sur stderr
    #[arg(long, global = true)]
    pub json: bool,
    /// Niveau global du journal ; prime sur l'environnement
    #[arg(long, global = true, value_name = "NIVEAU")]
    pub log_level: Option<LogLevel>,
    /// Fichier de journal, ouvert en ajout ; stderr sinon
    #[arg(long, global = true, value_name = "CHEMIN")]
    pub log_file: Option<PathBuf>,
    /// Ce qu'il faut faire.
    #[command(subcommand)]
    pub command: Command,
}

impl Cli {
    /// La forme de sortie demandée.
    #[must_use]
    pub fn format(&self) -> Format {
        if self.json {
            Format::Json
        } else {
            Format::Text
        }
    }

    /// Où le journal va, d'après `--log-file`.
    #[must_use]
    pub fn journal(&self) -> Journal {
        if self.log_file.is_some() {
            Journal::File
        } else {
            Journal::Stderr
        }
    }

    /// Pose `--log-level` et `--log-file` sur le journal que la configuration
    /// a donné ; sans l'un ni l'autre, la configuration reste telle quelle.
    #[must_use]
    pub fn logging(&self, mut log: LogConfig) -> LogConfig {
        if let Some(level) = self.log_level {
            level.directive().clone_into(&mut log.filter);
        }
        if let Some(path) = &self.log_file {
            log.file = Some(path.clone());
        }
        log
    }
}

/// Sous-commandes du jalon M8 (le journal des tickets). Chacune est là
/// pour que `--help` dise ce que `svarog` sait faire ; une variante nue
/// répond « pas encore disponible » (code 1) jusqu'à ce que son ticket lui
/// donne ses arguments et son cas d'usage (`run.rs`).
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Sonder des médias : ce que Svarog en voit
    Probe {
        /// Médias à sonder, un résultat par fichier dans cet ordre
        #[arg(required = true, value_name = "FICHIER")]
        files: Vec<PathBuf>,
    },
    /// Transcrire un média en SRT, VTT ou JSON
    Transcribe,
    /// Rendre un projet en fichier vidéo
    Render(RenderArgs),
    /// Inspecter, valider, migrer ou exporter un projet
    Project,
    /// Écrire le schéma JSON du format de projet
    Schema,
    /// Localiser une vidéo d'une langue vers une autre
    Localize,
    /// Localiser un lot de vidéos
    Batch,
    /// Générer les complétions d'un shell
    Completions,
}

/// Ce que `svarog render` demande (SV-172).
///
/// Ni `--range` ni `--loudness`, que le jalon nommait, et pour deux
/// motifs qui ne sont plus le même. `--loudness` : rien dans le domaine
/// ne porte de cible de normalisation (SV-084), il n'y aurait rien à
/// appeler. `--range` : le moteur sait rendre une fenêtre depuis SV-081,
/// mais l'option appartient au ticket qui la porte — elle doit donner à
/// la ligne de commande une grammaire d'intervalle et nommer les refus
/// qui lui sont propres (`RangeOffFrame`), ce que
/// SV-081 a laissé hors de son périmètre. SV-152 est dans le même état
/// pour `render_start` ; le journal des tickets porte l'écart.
#[derive(Debug, Args)]
pub struct RenderArgs {
    /// Projet à rendre
    #[arg(value_name = "PROJET")]
    pub project: PathBuf,
    /// Fichier vidéo à écrire
    #[arg(long, value_name = "FICHIER")]
    pub out: PathBuf,
    /// Forme de la sortie
    #[arg(long, value_name = "PRESET")]
    pub preset: Preset,
}

/// Forme de la sortie, `--preset`.
///
/// Les trois formes nommées du domaine, et pas son encodage sur mesure :
/// `OutputPreset::Custom` demanderait le codec, le contrôle de débit, le
/// facteur de qualité, le codec audio et le conteneur, cinq options pour
/// une combinaison que personne n'a réclamée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
// clap écrit ces lignes-là dans `--help` : un accent grave posé pour
// rustdoc s'y verrait tel quel.
#[expect(clippy::doc_markdown, reason = "ces doc-comments sont de l'interface")]
pub enum Preset {
    /// H.264 1920 × 1080, AAC, MP4
    #[value(name = "youtube-1080p")]
    YouTube1080p,
    /// H.264 3840 × 2160, AAC, MP4
    #[value(name = "youtube-2160p")]
    YouTube2160p,
    /// ProRes proxy, PCM, QuickTime
    #[value(name = "prores-proxy")]
    ProResProxy,
}

/// Niveau global du journal, `--log-level`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LogLevel {
    /// Tout, jusqu'aux détails internes
    Trace,
    /// Ce qui aide à diagnostiquer
    Debug,
    /// Le cours normal des choses
    Info,
    /// Ce qui a été contourné
    Warn,
    /// Ce qui a échoué
    Error,
}

impl LogLevel {
    // Directive à la syntaxe de `RUST_LOG`, ce que `platform::log` lit.
    fn directive(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

/// Ce que la ligne de commande demande au binaire.
#[derive(Debug)]
pub enum Invocation {
    /// Exécuter la commande.
    Run(Cli),
    /// S'arrêter là, le code déjà décidé : aide ou version écrites sur
    /// stdout, ou refus écrit sur stderr.
    Done(ExitCode),
}

/// Lit les arguments du processus, `argv[0]` compris.
///
/// L'aide et la version sortent sur stdout avec le code 0 ; un refus de
/// clap sort sur stderr, texte ou JSON selon `--json`, avec le code 1.
pub fn parse<I, T>(args: I) -> Invocation
where
    I: IntoIterator<Item = T>,
    T: Into<OsString>,
{
    let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    match Cli::try_parse_from(&args) {
        Ok(cli) => Invocation::Run(cli),
        Err(source) if source.use_stderr() => {
            let format = if wants_json(&args) {
                Format::Json
            } else {
                Format::Text
            };
            // Le journal n'est pas encore posé : stderr est le seul lecteur.
            Invocation::Done(report(format, Journal::Stderr, &Error::Args { source }))
        }
        Err(help) => {
            // stdout fermé : l'aide n'a plus de lecteur, le code reste 0.
            let _ = help.print();
            Invocation::Done(ExitCode::SUCCESS)
        }
    }
}

// clap n'a pas rendu de `Cli` : les arguments bruts disent si le refus doit
// sortir en JSON, jusqu'au `--` qui clôt les options.
fn wants_json(args: &[OsString]) -> bool {
    args.iter()
        .skip(1)
        .take_while(|arg| *arg != "--")
        .any(|arg| *arg == "--json")
}

#[cfg(test)]
mod tests;
