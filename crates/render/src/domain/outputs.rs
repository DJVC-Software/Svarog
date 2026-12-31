//! Les deux énumérations auxiliaires qu'[`Error`](crate::Error) nomme
//! autour de ffmpeg : laquelle des deux sorties d'un graphe, et quel
//! fichier un rendu lit ou écrit.
//!
//! Elles vivent hors d'`error.rs` pour la même raison qu'[`Unsupported`]
//! (`unsupported.rs`) : ce sont des valeurs de champ, pas des règles, et
//! `error.rs` n'a à porter que la liste des refus.
//!
//! Aucune des deux ne porte de chemin : [`Error`](crate::Error) n'a pas de
//! destructeur (voir l'en-tête d'`error.rs`), et le fichier en cause est
//! **nommé** ici quand son chemin va au journal
//! (docs/INGENIERIE.md § 7).
//!
//! [`Unsupported`]: crate::Unsupported

use std::fmt::{self, Display, Formatter};

/// Laquelle des deux sorties d'un graphe de filtres
/// ([`FilterGraph::outputs`](crate::FilterGraph::outputs)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphOutput {
    /// La première, que `-map` encode en vidéo.
    Video,
    /// La seconde, que `-map` encode en audio.
    Audio,
}

impl Display for GraphOutput {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Video => "vidéo",
            Self::Audio => "audio",
        })
    }
}

/// Le fichier qu'un rendu lit ou écrit autour de ce que ffmpeg fait.
///
/// Nommé plutôt que porté : un `PathBuf` donnerait un destructeur à
/// [`Error`](crate::Error). Le chemin est au journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderFile {
    /// Le dossier provisoire d'un rendu, où vont ses deux scripts.
    WorkDir,
    /// Le script de filtres que `-/filter_complex` lit.
    FilterScript,
    /// Le `.srt` que la demande de rendu nomme.
    SubtitleSource,
    /// Le script ASS tiré de ce `.srt` pour l'incrustation.
    SubtitleScript,
    /// Le `.srt` livré à côté de la sortie
    /// ([`RenderOutput::sidecar_path`](crate::RenderOutput::sidecar_path)).
    Sidecar,
}

impl Display for RenderFile {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::WorkDir => "dossier provisoire du rendu",
            Self::FilterScript => "script de filtres",
            Self::SubtitleSource => "fichier de sous-titres de la demande",
            Self::SubtitleScript => "script de sous-titres à incruster",
            Self::Sidecar => "sous-titres à livrer à côté de la sortie",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_graph_output_and_render_file_names_itself_in_french() {
        assert_eq!(GraphOutput::Video.to_string(), "vidéo");
        assert_eq!(GraphOutput::Audio.to_string(), "audio");
        let named = [
            (RenderFile::WorkDir, "dossier provisoire du rendu"),
            (RenderFile::FilterScript, "script de filtres"),
            (
                RenderFile::SubtitleSource,
                "fichier de sous-titres de la demande",
            ),
            (
                RenderFile::SubtitleScript,
                "script de sous-titres à incruster",
            ),
            (
                RenderFile::Sidecar,
                "sous-titres à livrer à côté de la sortie",
            ),
        ];
        for (file, text) in named {
            assert_eq!(file.to_string(), text);
        }
    }
}
