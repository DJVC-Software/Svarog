//! L'écriture du graphe dans la syntaxe de `-filter_complex` :
//!
//! ```text
//! [0:v:0]scale=w=1920:h=1080[v1];[v1][v2]overlay=x=0:y=0[v3]
//! ```
//!
//! Un nœud s'écrit `[entrées]nom=clé=valeur:clé=valeur[sorties]`, les
//! nœuds se suivent séparés par `;`, chaque flux nommé par son étiquette :
//! jamais la forme en chaîne (`a,b`), qui laisserait ffmpeg deviner les
//! liaisons. Chaque valeur d'option passe par les deux niveaux
//! d'échappement d'`escape.rs`, dans l'ordre. Le graphe ne dit rien de
//! ses entrées ni de ses sorties : les premières sont les `-i`, les
//! secondes les `-map`, tous deux à l'adaptateur (SV-079).

use std::fmt::{self, Display, Formatter};

use super::FilterGraph;
use super::escape::{graph_text, option_value};
use super::label::{AudioLabel, Label, Pad, VideoLabel};
use super::node::FilterNode;

impl Display for VideoLabel {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write_pad(f, self.0, 'v')
    }
}

impl Display for AudioLabel {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write_pad(f, self.0, 'a')
    }
}

fn write_pad(f: &mut Formatter<'_>, pad: Pad, kind: char) -> fmt::Result {
    match pad {
        Pad::Stream { input, stream } => write!(f, "[{input}:{kind}:{stream}]"),
        Pad::Generated(number) => write!(f, "[{kind}{number}]"),
    }
}

impl Display for Label {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Video(label) => label.fmt(f),
            Self::Audio(label) => label.fmt(f),
        }
    }
}

impl Display for FilterNode {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for label in &self.inputs {
            write!(f, "{label}")?;
        }
        f.write_str(&self.name)?;
        for (index, (key, value)) in self.args.iter().enumerate() {
            let separator = if index == 0 { '=' } else { ':' };
            write!(f, "{separator}{key}={}", graph_text(&option_value(value)))?;
        }
        for label in &self.outputs {
            write!(f, "{label}")?;
        }
        Ok(())
    }
}

impl Display for FilterGraph {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for (index, node) in self.nodes.iter().enumerate() {
            if index > 0 {
                f.write_str(";")?;
            }
            write!(f, "{node}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::graph::{Input, Labels};

    use super::*;

    #[test]
    fn stream_labels_name_the_input_the_kind_and_the_rank() {
        let mut graph = FilterGraph::new((Labels::default().video(), Labels::default().audio()));
        let first = graph.add_input(Input::File("a.mp4".into()));
        let second = graph.add_input(Input::File("b.mp4".into()));
        assert_eq!(first.video(0).to_string(), "[0:v:0]");
        assert_eq!(second.video(0).to_string(), "[1:v:0]");
        assert_eq!(second.audio(2).to_string(), "[1:a:2]");
    }

    #[test]
    fn generated_labels_carry_their_kind_and_number() {
        let mut labels = Labels::default();
        for _ in 0..11 {
            labels.video();
        }
        assert_eq!(labels.video().to_string(), "[v12]");
        assert_eq!(Label::from(labels.audio()).to_string(), "[a1]");
    }

    #[test]
    fn a_graph_writes_its_nodes_separated_by_semicolons_with_their_labels() {
        let mut labels = Labels::default();
        let (v1, v2, v3) = (labels.video(), labels.video(), labels.video());
        let mut graph = FilterGraph::new((v3, labels.audio()));
        let source = graph.add_input(Input::File("a.mp4".into()));
        graph.nodes.push(FilterNode::new(
            "scale",
            [("w", "1920"), ("h", "1080")],
            [source.video(0).into()],
            [v1.into()],
        ));
        graph.nodes.push(FilterNode::new(
            "overlay",
            [("x", "0"), ("y", "0")],
            [v1.into(), v2.into()],
            [v3.into()],
        ));
        assert_eq!(
            graph.to_string(),
            "[0:v:0]scale=w=1920:h=1080[v1];[v1][v2]overlay=x=0:y=0[v3]"
        );
    }

    #[test]
    fn a_node_without_option_writes_its_name_alone_and_a_source_has_no_input() {
        let mut labels = Labels::default();
        let (a1, a2) = (labels.audio(), labels.audio());
        let source = FilterNode::new::<&str, &str>("anullsrc", [], [], [a1.into()]);
        assert_eq!(source.to_string(), "anullsrc[a1]");
        let plain = FilterNode::new::<&str, &str>("anull", [], [a1.into()], [a2.into()]);
        assert_eq!(plain.to_string(), "[a1]anull[a2]");
    }

    #[test]
    fn drawtext_escapes_the_text_and_the_font_path_twice() {
        let mut labels = Labels::default();
        let (v1, v2) = (labels.video(), labels.video());
        let node = FilterNode::new(
            "drawtext",
            [
                ("text", "it's 12:30, go"),
                ("fontfile", r"C:\Windows\Fonts\arial.ttf"),
                ("enable", "between(t,1,2)"),
            ],
            [v1.into()],
            [v2.into()],
        );
        assert_eq!(
            node.to_string(),
            concat!(
                r"[v1]drawtext=text=it\\\'s 12\\:30\, go",
                r":fontfile=C\\:\\\\Windows\\\\Fonts\\\\arial.ttf",
                r":enable=between(t\,1\,2)[v2]",
            )
        );
    }
}
