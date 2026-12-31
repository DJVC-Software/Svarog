//! Un graphe réduit à l'une de ses sorties (SV-412) : la lecture rend
//! l'image et le son à part, et une sortie que rien ne consomme refuse le
//! lancement (« output … unconnected »). Ce que l'autre sortie seule lit
//! s'en va donc — ses nœuds, et les fichiers d'entrée qu'aucun nœud gardé
//! ne lit, sans quoi ffmpeg les ouvrirait encore : une image fixe en
//! boucle, une source `lavfi` qui génère ses trames pour rien.

use std::collections::{HashMap, HashSet};

use crate::domain::GraphOutput;

use super::label::{AudioLabel, Label, Pad, VideoLabel};
use super::{FilterGraph, FilterNode};

impl FilterGraph {
    /// Le graphe de ce que `output` lit, et de rien d'autre ; l'autre
    /// sortie n'y est plus écrite, et ne se donne pas à `-map`.
    ///
    /// Un nœud se garde entier dès qu'une de ses sorties est lue : le
    /// compilateur ne pose aucun nœud qui écrive à la fois de l'image et
    /// du son (`concat` en a un par genre), si bien qu'aucune sortie de
    /// nœud gardé ne reste sans lecteur.
    #[must_use]
    pub(crate) fn keeping(&self, output: GraphOutput) -> Self {
        let root = match output {
            GraphOutput::Video => Label::from(self.outputs.0),
            GraphOutput::Audio => Label::from(self.outputs.1),
        };
        let kept = self.ancestors(root);
        let nodes: Vec<&FilterNode> = self
            .nodes
            .iter()
            .zip(&kept)
            .filter_map(|(node, keep)| keep.then_some(node))
            .collect();
        let renumbered = renumbering(&nodes);
        let mut inputs: Vec<(usize, usize)> =
            renumbered.iter().map(|(old, new)| (*new, *old)).collect();
        inputs.sort_unstable();
        Self {
            inputs: inputs
                .into_iter()
                .map(|(_, old)| self.inputs[old].clone())
                .collect(),
            nodes: nodes
                .into_iter()
                .map(|node| renumbered_node(node, &renumbered))
                .collect(),
            outputs: self.outputs,
        }
    }

    /// Pour chaque nœud, dans l'ordre : écrit-il ce dont `root` dépend ?
    /// Jusqu'au point fixe, l'ordre des nœuds ne disant pas celui de
    /// leurs liens.
    fn ancestors(&self, root: Label) -> Vec<bool> {
        let mut wanted = HashSet::from([root]);
        let mut kept = vec![false; self.nodes.len()];
        let mut grew = true;
        while grew {
            grew = false;
            for (node, keep) in self.nodes.iter().zip(kept.iter_mut()) {
                if !*keep && node.outputs.iter().any(|label| wanted.contains(label)) {
                    *keep = true;
                    wanted.extend(node.inputs.iter().copied());
                    grew = true;
                }
            }
        }
        kept
    }
}

/// La nouvelle position de chaque fichier que `nodes` lisent, dans
/// l'ordre de l'ancienne.
fn renumbering(nodes: &[&FilterNode]) -> HashMap<usize, usize> {
    let mut read: Vec<usize> = nodes
        .iter()
        .flat_map(|node| node.inputs.iter().filter_map(|label| stream_input(*label)))
        .collect();
    read.sort_unstable();
    read.dedup();
    read.into_iter()
        .enumerate()
        .map(|(new, old)| (old, new))
        .collect()
}

/// Le fichier d'où vient `label`, si c'est un flux d'entrée.
fn stream_input(label: Label) -> Option<usize> {
    match pad(label) {
        Pad::Stream { input, .. } => Some(input),
        Pad::Generated(_) => None,
    }
}

const fn pad(label: Label) -> Pad {
    match label {
        Label::Video(VideoLabel(pad)) | Label::Audio(AudioLabel(pad)) => pad,
    }
}

/// `node`, ses flux d'entrée renvoyés aux fichiers renumérotés.
fn renumbered_node(node: &FilterNode, renumbered: &HashMap<usize, usize>) -> FilterNode {
    let relabel = |label: &Label| {
        let Pad::Stream { input, stream } = pad(*label) else {
            return *label;
        };
        // Tout fichier qu'un nœud gardé lit est dans la table : elle est
        // faite de ces lectures (`renumbering`).
        let moved = Pad::Stream {
            input: renumbered.get(&input).copied().unwrap_or(input),
            stream,
        };
        match label {
            Label::Video(_) => Label::Video(VideoLabel(moved)),
            Label::Audio(_) => Label::Audio(AudioLabel(moved)),
        }
    };
    FilterNode {
        name: node.name.clone(),
        args: node.args.clone(),
        inputs: node.inputs.iter().map(relabel).collect(),
        outputs: node.outputs.clone(),
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::GraphOutput;
    use crate::graph::{FilterGraph, FilterNode, Input, Labels};

    /// Un fichier d'image seule, un fichier de son seul et un fichier qui
    /// porte les deux : `[v1]` superpose les deux images, `[a1]` mélange
    /// les deux sons.
    fn mixed() -> FilterGraph {
        let mut labels = Labels::default();
        let (video, audio) = (labels.video(), labels.audio());
        let mut graph = FilterGraph::new((video, audio));
        let still = graph.add_input(Input::Still("logo.png".into()));
        let music = graph.add_input(Input::File("musique.wav".into()));
        let shot = graph.add_input(Input::File("plan.mp4".into()));
        graph.nodes.push(FilterNode::new::<&str, &str>(
            "amix",
            [],
            [music.audio(0).into(), shot.audio(0).into()],
            [audio.into()],
        ));
        graph.nodes.push(FilterNode::new::<&str, &str>(
            "overlay",
            [],
            [shot.video(0).into(), still.video(0).into()],
            [video.into()],
        ));
        graph
    }

    #[test]
    fn keeping_the_picture_drops_the_sound_nodes_and_the_files_only_they_read() {
        let picture = mixed().keeping(GraphOutput::Video);
        assert_eq!(picture.to_string(), "[1:v:0][0:v:0]overlay[v1]");
        assert_eq!(
            picture.inputs,
            [
                Input::Still("logo.png".into()),
                Input::File("plan.mp4".into())
            ]
        );
    }

    #[test]
    fn keeping_the_sound_drops_the_picture_nodes_and_renumbers_the_files() {
        let sound = mixed().keeping(GraphOutput::Audio);
        assert_eq!(sound.to_string(), "[0:a:0][1:a:0]amix[a1]");
        assert_eq!(
            sound.inputs,
            [
                Input::File("musique.wav".into()),
                Input::File("plan.mp4".into())
            ]
        );
    }

    #[test]
    fn a_chain_written_out_of_order_is_kept_whole() {
        let mut labels = Labels::default();
        let (video, audio) = (labels.video(), labels.audio());
        let middle = labels.video();
        let mut graph = FilterGraph::new((video, audio));
        let shot = graph.add_input(Input::File("plan.mp4".into()));
        graph.nodes.push(FilterNode::new::<&str, &str>(
            "null",
            [],
            [middle.into()],
            [video.into()],
        ));
        graph.nodes.push(FilterNode::new::<&str, &str>(
            "scale",
            [],
            [shot.video(0).into()],
            [middle.into()],
        ));
        let picture = graph.keeping(GraphOutput::Video);
        assert_eq!(picture.nodes, graph.nodes);
        assert_eq!(picture.inputs, graph.inputs);
    }
}
