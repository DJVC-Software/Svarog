//! Ce qui empêche `svarog` d'aboutir, et le code de sortie que chaque cause
//! vaut. Les erreurs des cas d'usage arrivent ici, une variante par port,
//! avec leur [`Exit`] : celles de `media` pour `probe`, celles de la
//! frontière pour le reste.

use std::io;

use svarog_media::BinariesError;
use svarog_platform::{config, log};

use crate::exit::Exit;

/// Cause d'un arrêt, avec son message pour l'humain ou pour `--json`.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// clap refuse la ligne de commande : sous-commande ou option inconnue,
    /// valeur invalide, argument manquant.
    #[error("{}", one_line(.source))]
    Args {
        /// Refus complet, avec l'usage et le conseil `--help`.
        source: clap::Error,
    },
    /// La sous-commande est déclarée, son ticket n'est pas livré.
    #[error("la commande « {name} » n'est pas encore disponible ({ticket})")]
    NotYetAvailable {
        /// Nom tel que tapé.
        name: &'static str,
        /// Ticket qui la livre.
        ticket: &'static str,
    },
    /// La configuration (fichier, `SVAROG_*`, `RUST_LOG`) ne se charge pas ;
    /// le message de `platform` nomme déjà le fichier ou la variable.
    #[error(transparent)]
    Config {
        /// Détail de `platform`.
        #[from]
        source: config::Error,
    },
    /// Le journal ne se pose pas ; le message de `platform` nomme déjà le
    /// filtre ou le fichier.
    #[error(transparent)]
    Log {
        /// Détail de `platform`.
        #[from]
        source: log::Error,
    },
    /// ffmpeg et ffprobe ne se trouvent pas, ou ne conviennent pas ; le
    /// message de `media` dit où on a cherché, ou ce qui manque.
    #[error(transparent)]
    Binaries {
        /// Détail de `media`.
        #[from]
        source: BinariesError,
    },
    /// Un média ne se sonde pas ; le message de `media` nomme déjà le
    /// chemin.
    #[error(transparent)]
    Media {
        /// Détail de `media`.
        #[from]
        source: svarog_media::Error,
    },
    /// L'exécuteur sur lequel la détection de ffmpeg bloque ne démarre pas.
    #[error("démarrer l'exécuteur : {source}")]
    Runtime {
        /// Détail du système.
        source: io::Error,
    },
    /// stdout ne prend plus ce que la commande a produit : fermé, tube
    /// rompu, ou un chemin qui ne s'écrit pas en JSON.
    #[error("écrire le résultat : {source}")]
    Output {
        /// Détail du système ou de la sérialisation.
        source: io::Error,
    },
    /// Le projet ne se lit pas ; le message de `project` nomme déjà le
    /// fichier et ce qui l'empêche.
    #[error(transparent)]
    Project {
        /// Détail de `project`.
        #[from]
        source: svarog_project::Error,
    },
    /// Le rendu a été refusé au lancement, ou a échoué en route ; le
    /// message de `render` dit sous quelle variante.
    #[error(transparent)]
    Render {
        /// Détail de `render`.
        #[from]
        source: svarog_render::Error,
    },
    /// La file ne rend plus l'état du rendu qu'elle a nommé, alors qu'on
    /// l'attendait encore : elle n'oublie que des rendus terminés.
    #[error("la file a perdu le rendu en cours")]
    RenderLost,
}

impl Error {
    /// Le code de sortie que cette cause vaut.
    #[must_use]
    pub fn exit(&self) -> Exit {
        match self {
            Self::Args { .. } | Self::NotYetAvailable { .. } => Exit::Usage,
            // Un fichier de configuration qui ne se lit pas est une entrée
            // absente ; un fichier ou une variable qui se lit mais ne se
            // comprend pas est une configuration invalide.
            Self::Config { source } => match source {
                config::Error::Read { .. } => Exit::Input,
                config::Error::Parse { .. }
                | config::Error::LogFormat { .. }
                | config::Error::Offline { .. }
                | config::Error::Tts { .. } => Exit::Usage,
            },
            Self::Log { source } => match source {
                log::Error::Filter { .. } => Exit::Usage,
                log::Error::File { .. } => Exit::Input,
                log::Error::AlreadyInitialized { .. } => Exit::Execution,
            },
            Self::Media { source } => media_exit(source),
            // Un projet est une entrée : absent, illisible, d'un schéma
            // que ce logiciel ne lit pas, ou mal formé, il ne se lit pas.
            // Les variantes d'écriture de `project` ne sortent pas d'une
            // lecture, seule porte ouverte de la CLI sur ce domaine.
            Self::Project { .. } => Exit::Input,
            Self::Render { source } => render_exit(source),
            Self::Binaries { .. }
            | Self::Runtime { .. }
            | Self::Output { .. }
            | Self::RenderLost => Exit::Execution,
        }
    }
}

// Un fichier absent, tronqué ou que le moteur ne joue pas est une entrée ;
// une sonde qui dépasse son délai est ffmpeg qui a échoué. Les autres
// variantes ne sortent pas d'une sonde (index, cache, import) : si l'une
// arrivait ici, ce serait le moteur, pas le fichier.
fn media_exit(source: &svarog_media::Error) -> Exit {
    match source {
        svarog_media::Error::NotFound { .. }
        | svarog_media::Error::Unreadable { .. }
        | svarog_media::Error::Unsupported { .. } => Exit::Input,
        _ => Exit::Execution,
    }
}

// Ce que l'entrée nomme et qui n'est pas là, ou que le compilateur ne sait
// pas traduire, est une entrée : le projet, sa timeline, ses médias, ses
// polices, la sortie demandée. Ce qui casse en route — un fichier de
// travail, ffmpeg, un fil — est une exécution, et un pourcentage hors
// bornes ou un graphe vide sont du moteur, pas de l'appel. L'annulation
// garde son code à elle : c'est celui que Ctrl-C doit produire, et la file
// la distingue de l'échec pour cela.
//
// Sans joker : une variante nouvelle ne compile pas sans son code.
fn render_exit(source: &svarog_render::Error) -> Exit {
    use svarog_render::Error as Refusal;
    match source {
        Refusal::RangeOutsideTimeline { .. }
        | Refusal::RangeOffFrame { .. }
        | Refusal::EmptyOutputPath
        | Refusal::CrfOutOfRange { .. }
        | Refusal::IncompatibleContainer { .. }
        | Refusal::Unsupported { .. }
        | Refusal::EmptyTimeline
        | Refusal::NoVideoTrack
        | Refusal::UnknownMedia { .. }
        | Refusal::FontNotFound { .. }
        | Refusal::SpeedOutOfRange { .. }
        | Refusal::TransitionWithoutHandle { .. }
        | Refusal::TransitionOutsideTimeline { .. }
        | Refusal::TransitionShorterThanAFrame { .. }
        | Refusal::TimeOverflow { .. }
        | Refusal::Srt { .. }
        | Refusal::SubtitleFontName
        | Refusal::SubtitlePathNotUtf8
        | Refusal::FrameTooNarrow { .. }
        | Refusal::FrameMismatch { .. } => Exit::Input,
        // Un index présenté ailleurs n'est pas une faute de l'appel : la
        // CLI ne proxifie aucun index, donc y arriver serait un câblage
        // fautif, du moteur et non de la ligne de commande.
        Refusal::PresentedMediaIndex
        | Refusal::PercentOutOfRange { .. }
        | Refusal::EmptyGraph
        | Refusal::UnproducedOutput { .. }
        | Refusal::File { .. }
        | Refusal::Spawn { .. }
        | Refusal::FrameSize { .. }
        | Refusal::Follow { .. }
        | Refusal::Ffmpeg { .. }
        | Refusal::Worker { .. } => Exit::Execution,
        Refusal::Cancelled => Exit::Interrupted,
    }
}

// clap rend le refus sur plusieurs lignes : le motif, puis selon le cas
// `[possible values: …]` ou un conseil, l'usage, le rappel de `--help`. Sous
// `--json` et dans le journal, une seule ligne porte tout — la forme machine
// n'en sait pas moins que la forme texte —, sans le préfixe `error: ` que
// la forme texte ajoute déjà.
fn one_line(error: &clap::Error) -> String {
    let rendered = error.to_string();
    let joined = rendered
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    joined.strip_prefix("error: ").unwrap_or(&joined).to_owned()
}

#[cfg(test)]
mod tests;
