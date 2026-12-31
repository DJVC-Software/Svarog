//! Ce dont un graphe est fait : les entrées que ffmpeg ouvre avant lui,
//! et les nœuds qui les transforment.

use std::path::PathBuf;

use svarog_media::ImageSequence;

use super::label::Label;

/// Ce que ffmpeg reçoit par `-i`, dans l'ordre de
/// [`FilterGraph::inputs`](crate::FilterGraph::inputs).
///
/// Une entrée est un fichier, pas un flux : ffmpeg le décode une fois et
/// le graphe en prend le flux vidéo par `[N:v:k]` et le flux audio par
/// `[N:a:k]` (voir [`InputIndex`](crate::InputIndex)) ; une entrée par
/// flux décoderait le même fichier deux fois. Le graphe ne l'écrit pas :
/// c'est l'adaptateur (SV-079) qui la traduit en arguments, devant le
/// `-filter_complex`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// Un média du disque : `-i <chemin>`.
    File(PathBuf),
    /// Une image fixe du disque, lue en boucle : `-loop 1 -i <chemin>`.
    /// Sans boucle, elle ne donnerait qu'une trame, et le clip qui la pose
    /// pour plusieurs secondes n'aurait rien à tailler (SV-401).
    Still(PathBuf),
    /// Une suite d'images du disque, lue comme une vidéo (SV-433) :
    /// `-framerate <cadence> -start_number <n> -i <motif>`. Sans cadence,
    /// `image2` la lirait à 25 i/s et le rendu ne poserait pas les trames
    /// que l'import a comptées.
    Sequence {
        /// Le motif, `…/frames/%05d.png`.
        pattern: PathBuf,
        /// Sa cadence et son premier numéro.
        sequence: ImageSequence,
    },
    /// Une source que libavfilter génère, `-f lavfi -i <description>` —
    /// `testsrc`, `sine` — : les médias des tests, qui n'ont pas de
    /// fichier (docs/INGENIERIE.md § 3.5).
    Lavfi(String),
}

/// Un filtre du graphe : son nom, ses options, ce qu'il lit et ce qu'il
/// écrit.
///
/// Les options gardent leur valeur brute — `it's 12:30`, `C:\Fonts\a.ttf`
/// — : c'est l'écriture ([`Display`](std::fmt::Display)) qui les échappe,
/// pas la construction. Nom et clés sont les identifiants de
/// `ffmpeg -filters` et `ffmpeg -h filter=<nom>` ; ils ne s'échappent pas,
/// ffmpeg ne le permet pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterNode {
    /// Nom du filtre : `scale`, `overlay`, `drawtext`…
    pub name: String,
    /// Options, dans l'ordre d'écriture : `(clé, valeur)`.
    pub args: Vec<(String, String)>,
    /// Ce que le filtre lit, dans l'ordre de ses pads ; vide pour une
    /// source (`color`, `sine`).
    pub inputs: Vec<Label>,
    /// Ce que le filtre écrit, dans l'ordre de ses pads.
    pub outputs: Vec<Label>,
}

impl FilterNode {
    /// Le filtre `name` avec ses options, relié à `inputs` et `outputs`.
    pub fn new<K, V>(
        name: impl Into<String>,
        args: impl IntoIterator<Item = (K, V)>,
        inputs: impl IntoIterator<Item = Label>,
        outputs: impl IntoIterator<Item = Label>,
    ) -> Self
    where
        K: Into<String>,
        V: Into<String>,
    {
        Self {
            name: name.into(),
            args: args
                .into_iter()
                .map(|(key, value)| (key.into(), value.into()))
                .collect(),
            inputs: inputs.into_iter().collect(),
            outputs: outputs.into_iter().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::graph::Labels;

    use super::*;

    #[test]
    fn new_keeps_the_name_the_options_in_order_and_the_links() {
        let mut labels = Labels::default();
        let (from, to) = (labels.video(), labels.video());
        let node = FilterNode::new(
            "scale",
            [("w", "1920"), ("h", "1080")],
            [Label::from(from)],
            [Label::from(to)],
        );
        assert_eq!(
            node,
            FilterNode {
                name: "scale".to_owned(),
                args: vec![
                    ("w".to_owned(), "1920".to_owned()),
                    ("h".to_owned(), "1080".to_owned()),
                ],
                inputs: vec![Label::Video(from)],
                outputs: vec![Label::Video(to)],
            }
        );
    }

    #[test]
    fn a_source_has_no_input_and_a_filter_may_have_no_option() {
        let mut labels = Labels::default();
        let out = labels.audio();
        let source = FilterNode::new::<&str, &str>("anullsrc", [], [], [Label::from(out)]);
        assert!(source.inputs.is_empty());
        assert!(source.args.is_empty());
        assert_eq!(source.outputs, [Label::Audio(out)]);
    }
}
