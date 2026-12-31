//! Les valeurs des quatre énumérations auxiliaires de
//! [`svarog_render::Error`], en `snake_case` (ADR 0007) : ce que `details`
//! publie d'un [`GraphOutput`], d'un [`RenderFile`], d'un [`Unsupported`]
//! et d'un [`SrtDefect`].
//!
//! Ces quatre-là sont des champs, pas des variantes : c'est la variante
//! qui porte le code, et un exemplaire par variante n'en fixe qu'une
//! valeur sur quinze (`svarog_render::fixtures`, SV-260). Les quinze
//! `match` sans joker d'ici sont le garde-fou qui manquait : une valeur
//! nouvelle ne compile plus tant qu'elle n'est pas nommée, et le test du
//! module les relit toutes en clair.
//!
//! Le nom publié est le `snake_case` du nom Rust de la valeur, comme un
//! code l'est de celui d'une variante : un lecteur retrouve l'une depuis
//! l'autre sans table de correspondance.

use svarog_render::{GraphOutput, RenderFile, SrtDefect, Unsupported};

/// Laquelle des deux sorties du graphe de filtres.
pub(super) const fn output(output: GraphOutput) -> &'static str {
    match output {
        GraphOutput::Video => "video",
        GraphOutput::Audio => "audio",
    }
}

/// Le fichier que le rendu lit ou écrit autour de ffmpeg.
pub(super) const fn file(file: RenderFile) -> &'static str {
    match file {
        RenderFile::WorkDir => "work_dir",
        RenderFile::FilterScript => "filter_script",
        RenderFile::SubtitleSource => "subtitle_source",
        RenderFile::SubtitleScript => "subtitle_script",
        RenderFile::Sidecar => "sidecar",
    }
}

/// Le trait de la timeline que le compilateur ne traduit pas encore.
pub(super) const fn unsupported(what: Unsupported) -> &'static str {
    match what {
        Unsupported::TransitionAcrossWindow => "transition_across_window",
        Unsupported::Subtitles => "subtitles",
    }
}

/// Ce qu'une ligne d'un fichier SRT a de mal formé.
pub(super) const fn defect(defect: SrtDefect) -> &'static str {
    match defect {
        SrtDefect::Number => "number",
        SrtDefect::Timing => "timing",
        SrtDefect::Range => "range",
        SrtDefect::Text => "text",
    }
}
