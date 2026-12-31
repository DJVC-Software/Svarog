//! Le graphe de filtres : ce que `-filter_complex` reçoit, construit en
//! Rust avant d'être écrit en texte (docs/INGENIERIE.md § 2.5).
//!
//! Le compilateur (SV-072 et suivants) traduit une timeline en un
//! [`FilterGraph`] : les fichiers que ffmpeg ouvre ([`Input`], dans
//! l'ordre des `-i`), les [`FilterNode`] qui les transforment, et les deux
//! étiquettes que l'adaptateur (SV-079) donnera à `-map` — une vidéo, une
//! audio, toujours les deux : une timeline sans son rend du silence. Les
//! nœuds se relient par des [`Label`] typés, [`VideoLabel`] ou
//! [`AudioLabel`] : ceux des flux d'entrée viennent d'[`InputIndex`], ceux
//! des sorties de nœud de [`Labels`], qui les numérote sans doublon. Le
//! texte du graphe est son [`Display`](std::fmt::Display) (`display.rs`),
//! qui échappe chaque valeur d'option en deux niveaux (`escape.rs`) — c'est
//! là que `drawtext` fait mal, avec un texte et un chemin de police.
//!
//! [`FilterGraph::validate`] dit si le graphe est lançable : au moins un
//! nœud, et chaque sortie écrite par un nœud. Une entrée de nœud qui ne
//! vient de nulle part, ou un nom de filtre inconnu, c'est ffmpeg qui le
//! refuse au lancement ; l'adaptateur en rapporte le journal.

use crate::domain::{Error, GraphOutput};

pub use self::label::{AudioLabel, InputIndex, Label, Labels, VideoLabel};
pub(crate) use self::master::Stage;
pub use self::node::{FilterNode, Input};

mod display;
mod escape;
mod label;
mod letterbox;
mod master;
mod node;
mod prune;

/// Un `filter_complex` : ses entrées, ses nœuds, ses deux sorties.
///
/// Les champs sont publics, comme ceux du domaine ; [`FilterGraph::validate`]
/// dit avant le lancement si l'ensemble tient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterGraph {
    /// Les fichiers, dans l'ordre des `-i` : le `N` de `[N:v:k]`.
    pub inputs: Vec<Input>,
    /// Les filtres, dans l'ordre d'écriture.
    pub nodes: Vec<FilterNode>,
    /// Ce que le rendu encode : la vidéo, puis l'audio.
    pub outputs: (VideoLabel, AudioLabel),
}

impl FilterGraph {
    /// Un graphe sans entrée ni nœud, dont les sorties sont fixées : le
    /// compilateur les tire de son [`Labels`] avant de construire ce qui
    /// les écrit.
    #[must_use]
    pub const fn new(outputs: (VideoLabel, AudioLabel)) -> Self {
        Self {
            inputs: Vec::new(),
            nodes: Vec::new(),
            outputs,
        }
    }

    /// Range `input` après les autres et rend sa position, d'où viennent
    /// ses étiquettes de flux — sans elle, le fichier est rangé mais aucune
    /// étiquette ne peut le désigner.
    #[must_use]
    pub fn add_input(&mut self, input: Input) -> InputIndex {
        self.inputs.push(input);
        InputIndex(self.inputs.len() - 1)
    }

    /// Un générateur d'étiquettes qui reprend au-delà de celles de ce
    /// graphe.
    ///
    /// Un [`Labels`] neuf rendrait `[v1]`, que le compilateur a déjà
    /// donnée à sa sortie vidéo : poser un nœud **derrière** un graphe
    /// compilé — l'aperçu d'une trame (`ffmpeg/frame.rs`) — demande de
    /// reprendre la numérotation là où elle s'est arrêtée, et le graphe
    /// est seul à savoir où. Les deux sorties comptent avec les nœuds,
    /// pour qu'un graphe qu'on lit sans ses nœuds ne les rouvre pas.
    ///
    /// `pub(crate)` : son seul appelant est l'adaptateur d'aperçu, et
    /// rien hors du crate ne pose de nœud à la main. Publique, elle
    /// élargirait la surface sans usage.
    #[must_use]
    pub(crate) fn labels(&self) -> Labels {
        let outputs = [Label::from(self.outputs.0), Label::from(self.outputs.1)];
        let written = self
            .nodes
            .iter()
            .flat_map(|node| node.outputs.iter().copied())
            .chain(outputs);
        let (mut video, mut audio) = (0, 0);
        for label in written {
            match label {
                Label::Video(VideoLabel(pad)) => video = video.max(pad.number()),
                Label::Audio(AudioLabel(pad)) => audio = audio.max(pad.number()),
            }
        }
        Labels::resuming(video, audio)
    }

    /// Le graphe est-il lançable ?
    ///
    /// # Errors
    ///
    /// [`Error::EmptyGraph`] sans aucun nœud ;
    /// [`Error::UnproducedOutput`] si l'une des deux sorties n'est écrite
    /// par aucun nœud, la vidéo jugée d'abord — un flux d'entrée n'est pas
    /// une sortie de graphe, `-map` le prend directement.
    pub fn validate(&self) -> Result<(), Error> {
        if self.nodes.is_empty() {
            return Err(Error::EmptyGraph);
        }
        let (video, audio) = self.outputs;
        let outputs = [
            (Label::from(video), GraphOutput::Video),
            (Label::from(audio), GraphOutput::Audio),
        ];
        for (label, output) in outputs {
            let written = self.nodes.iter().any(|node| node.outputs.contains(&label));
            if !written {
                return Err(Error::UnproducedOutput { output });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Refus, ou « acceptée » pour lire l'un comme l'autre dans une
    /// assertion.
    fn verdict(graph: &FilterGraph) -> String {
        graph
            .validate()
            .map_or_else(|error| error.to_string(), |()| "acceptée".to_owned())
    }

    /// Un fichier dont la vidéo passe par `scale` et l'audio par `anull`,
    /// vers les sorties du graphe.
    fn scaled() -> FilterGraph {
        let mut labels = Labels::default();
        let (video, audio) = (labels.video(), labels.audio());
        let mut graph = FilterGraph::new((video, audio));
        let source = graph.add_input(Input::File("a.mp4".into()));
        graph.nodes.push(FilterNode::new(
            "scale",
            [("w", "1920"), ("h", "1080")],
            [source.video(0).into()],
            [video.into()],
        ));
        graph.nodes.push(FilterNode::new::<&str, &str>(
            "anull",
            [],
            [source.audio(0).into()],
            [audio.into()],
        ));
        graph
    }

    #[test]
    fn add_input_numbers_the_files_in_order() {
        let mut graph = FilterGraph::new((Labels::default().video(), Labels::default().audio()));
        let first = graph.add_input(Input::File("a.mp4".into()));
        let second = graph.add_input(Input::Lavfi("sine=duration=1".to_owned()));
        assert_eq!((first, second), (InputIndex(0), InputIndex(1)));
        assert_eq!(
            graph.inputs,
            [
                Input::File("a.mp4".into()),
                Input::Lavfi("sine=duration=1".to_owned())
            ]
        );
    }

    #[test]
    fn a_graph_whose_outputs_are_written_by_nodes_is_accepted() {
        assert_eq!(verdict(&scaled()), "acceptée");
    }

    #[test]
    fn an_empty_graph_is_refused() {
        let mut graph = scaled();
        graph.nodes.clear();
        assert_eq!(verdict(&graph), "graphe de filtres vide");
        assert!(matches!(graph.validate(), Err(Error::EmptyGraph)));
    }

    #[test]
    fn an_output_that_no_node_writes_is_refused_and_named() {
        let mut graph = scaled();
        graph.nodes.remove(0);
        assert_eq!(
            verdict(&graph),
            "sortie vidéo du graphe écrite par aucun nœud"
        );
        let mut graph = scaled();
        graph.nodes.pop();
        assert_eq!(
            verdict(&graph),
            "sortie audio du graphe écrite par aucun nœud"
        );
        let mut graph = scaled();
        graph.nodes.clear();
        graph
            .nodes
            .push(FilterNode::new::<&str, &str>("anullsrc", [], [], []));
        assert!(
            matches!(
                graph.validate(),
                Err(Error::UnproducedOutput {
                    output: GraphOutput::Video
                })
            ),
            "la vidéo se juge avant l'audio"
        );
    }

    #[test]
    fn the_resumed_generator_never_gives_back_a_label_the_graph_uses() {
        let mut graph = scaled();
        // `scaled` a pris `[v1]` et `[a1]` : un générateur neuf les
        // réécrirait, celui du graphe reprend après.
        let mut labels = graph.labels();
        assert_eq!(labels.video().to_string(), "[v2]");
        assert_eq!(labels.audio().to_string(), "[a2]");
        // Un nœud de plus, et la reprise suit — c'est le graphe qui dit
        // où elle en est, pas l'appelant.
        let posed = graph.labels().video();
        graph.nodes.push(FilterNode::new::<&str, &str>(
            "null",
            [],
            [graph.outputs.0.into()],
            [posed.into()],
        ));
        assert_eq!(graph.labels().video().to_string(), "[v3]");
    }

    #[test]
    fn a_graph_without_generated_labels_starts_its_numbering_at_one() {
        // Les deux sorties viennent d'entrées : rien n'est numéroté.
        let graph = FilterGraph::new((InputIndex(0).video(0), InputIndex(0).audio(0)));
        assert_eq!(graph.labels().video().to_string(), "[v1]");
    }

    #[test]
    fn an_input_stream_is_not_a_graph_output() {
        let mut graph = scaled();
        graph.outputs.0 = InputIndex(0).video(0);
        assert_eq!(
            verdict(&graph),
            "sortie vidéo du graphe écrite par aucun nœud"
        );
    }
}
