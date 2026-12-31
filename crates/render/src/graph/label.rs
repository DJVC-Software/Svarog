//! Les étiquettes du graphe : ce qui relie une sortie de nœud à une
//! entrée, ou une entrée de nœud à un flux d'un fichier.
//!
//! ffmpeg ne connaît qu'une sorte d'étiquette, `[nom]` ; ici elles sont
//! typées, vidéo ou audio, pour qu'un `scale` ne reçoive pas un flux
//! audio à la compilation plutôt qu'au lancement. Deux origines :
//!
//! - `[N:v:k]` / `[N:a:k]` : le `k`-ième flux vidéo ou audio du `N`-ième
//!   fichier d'entrée, `N` étant la position dans
//!   [`FilterGraph::inputs`](crate::FilterGraph::inputs) — c'est
//!   [`InputIndex`], rendu par
//!   [`FilterGraph::add_input`](crate::FilterGraph::add_input), qui les
//!   forme, pour qu'une étiquette de flux désigne toujours une entrée qui
//!   existe ;
//! - `[vN]` / `[aN]` : la sortie d'un nœud, numérotée par [`Labels`], un
//!   compteur par genre, pour que deux nœuds n'écrivent jamais la même.

/// D'où vient un flux.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Pad {
    /// Un flux d'un fichier d'entrée.
    Stream {
        /// Position du fichier dans les entrées.
        input: usize,
        /// Rang du flux parmi ceux de son genre dans le fichier.
        stream: usize,
    },
    /// La sortie d'un nœud, numérotée par [`Labels`].
    Generated(u32),
}

impl Pad {
    /// Le numéro qu'un générateur lui a donné ; zéro pour un flux
    /// d'entrée, qu'aucun n'a numéroté.
    pub(super) const fn number(self) -> u32 {
        match self {
            Self::Generated(number) => number,
            Self::Stream { .. } => 0,
        }
    }
}

/// Étiquette d'un flux vidéo : `[N:v:k]` ou `[vN]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VideoLabel(pub(super) Pad);

/// Étiquette d'un flux audio : `[N:a:k]` ou `[aN]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AudioLabel(pub(super) Pad);

/// Une étiquette, de l'un ou l'autre genre : ce qu'un nœud lit et écrit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Label {
    /// Un flux vidéo.
    Video(VideoLabel),
    /// Un flux audio.
    Audio(AudioLabel),
}

impl From<VideoLabel> for Label {
    fn from(label: VideoLabel) -> Self {
        Self::Video(label)
    }
}

impl From<AudioLabel> for Label {
    fn from(label: AudioLabel) -> Self {
        Self::Audio(label)
    }
}

/// Position d'un fichier dans
/// [`FilterGraph::inputs`](crate::FilterGraph::inputs) : le `N` de
/// `[N:v:k]`.
///
/// Ne se forge pas : [`FilterGraph::add_input`](crate::FilterGraph::add_input)
/// le rend en même temps qu'il range le fichier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InputIndex(pub(super) usize);

impl InputIndex {
    /// Le `stream`-ième flux vidéo du fichier : `[N:v:stream]`.
    #[must_use]
    pub const fn video(self, stream: usize) -> VideoLabel {
        VideoLabel(Pad::Stream {
            input: self.0,
            stream,
        })
    }

    /// Le `stream`-ième flux audio du fichier : `[N:a:stream]`.
    #[must_use]
    pub const fn audio(self, stream: usize) -> AudioLabel {
        AudioLabel(Pad::Stream {
            input: self.0,
            stream,
        })
    }
}

/// Numérote les sorties des nœuds : `[v1]`, `[v2]`… et `[a1]`, `[a2]`…
///
/// Un compteur par genre, à partir de 1 ; chaque appel rend une étiquette
/// que personne n'a encore reçue de ce générateur. Un graphe se construit
/// avec un seul générateur.
#[derive(Debug, Default)]
pub struct Labels {
    video: u32,
    audio: u32,
}

impl Labels {
    /// Un générateur qui reprend après `video` étiquettes vidéo et
    /// `audio` audio.
    ///
    /// C'est ce que [`FilterGraph::labels`](crate::FilterGraph::labels)
    /// rend d'un graphe déjà construit : un générateur neuf écrirait
    /// `[v1]`, que le compilateur a donnée à sa sortie vidéo.
    pub(super) const fn resuming(video: u32, audio: u32) -> Self {
        Self { video, audio }
    }

    /// Une étiquette vidéo neuve.
    pub fn video(&mut self) -> VideoLabel {
        self.video += 1;
        VideoLabel(Pad::Generated(self.video))
    }

    /// Une étiquette audio neuve.
    pub fn audio(&mut self) -> AudioLabel {
        self.audio += 1;
        AudioLabel(Pad::Generated(self.audio))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_generator_call_gives_a_new_label_and_the_two_kinds_count_apart() {
        let mut labels = Labels::default();
        let first = labels.video();
        let second = labels.video();
        let audio = labels.audio();
        assert_ne!(first, second);
        assert_eq!(first, VideoLabel(Pad::Generated(1)));
        assert_eq!(second, VideoLabel(Pad::Generated(2)));
        assert_eq!(audio, AudioLabel(Pad::Generated(1)));
    }

    #[test]
    fn two_generators_are_independent() {
        let mut one = Labels::default();
        let mut other = Labels::default();
        assert_eq!(one.video(), other.video());
    }

    #[test]
    fn an_input_index_forms_stream_labels_of_both_genres() {
        let input = InputIndex(2);
        assert_eq!(
            input.video(0),
            VideoLabel(Pad::Stream {
                input: 2,
                stream: 0
            })
        );
        assert_eq!(
            input.audio(1),
            AudioLabel(Pad::Stream {
                input: 2,
                stream: 1
            })
        );
    }

    #[test]
    fn a_typed_label_converts_into_the_common_one_keeping_its_genre() {
        let mut labels = Labels::default();
        let video = labels.video();
        let audio = labels.audio();
        assert_eq!(Label::from(video), Label::Video(video));
        assert_eq!(Label::from(audio), Label::Audio(audio));
        assert_ne!(Label::from(video), Label::from(audio));
    }
}
