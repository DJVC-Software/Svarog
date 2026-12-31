//! Les bandes (SV-445) : l'image montée posée entière dans un autre cadre,
//! derrière le graphe compilé, quand la demande les veut
//! ([`Fit::Letterbox`](crate::Fit::Letterbox)).
//!
//! **Derrière, pas dedans.** Le compilateur monte au cadre du projet, et
//! tout ce qu'il pose — calques, sous-titres incrustés — est placé dans ce
//! cadre-là ; les bandes s'ajoutent à l'image finie, comme l'aperçu d'une
//! trame pose son échelle (`ffmpeg/frame.rs`).
//!
//! `scale` réduit sans déformer (`force_original_aspect_ratio=decrease`)
//! sur des dimensions paires, que le 4:2:0 de x264 exige ; `pad` centre
//! sur du noir ; `setsar=1` dit au lecteur que les pixels sont carrés,
//! sans quoi un rapport hérité de la source étirerait l'image à la
//! lecture.

use super::{FilterGraph, FilterNode};

impl FilterGraph {
    /// Ce graphe, sa sortie vidéo mise en bandes dans `frame` (largeur,
    /// hauteur).
    #[must_use]
    pub(crate) fn letterboxed(mut self, frame: (u32, u32)) -> Self {
        let (width, height) = (frame.0.to_string(), frame.1.to_string());
        let mut labels = self.labels();
        let (scaled, padded, square) = (labels.video(), labels.video(), labels.video());
        let scale = [
            ("w", width.clone()),
            ("h", height.clone()),
            ("force_original_aspect_ratio", "decrease".to_owned()),
            ("force_divisible_by", "2".to_owned()),
        ];
        let pad = [
            ("w", width),
            ("h", height),
            ("x", "(ow-iw)/2".to_owned()),
            ("y", "(oh-ih)/2".to_owned()),
            ("color", "black".to_owned()),
        ];
        let nodes = [
            FilterNode::new("scale", scale, [self.outputs.0.into()], [scaled.into()]),
            FilterNode::new("pad", pad, [scaled.into()], [padded.into()]),
            FilterNode::new("setsar", [("r", "1")], [padded.into()], [square.into()]),
        ];
        self.nodes.extend(nodes);
        self.outputs.0 = square;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::super::{AudioLabel, Labels, VideoLabel};
    use super::*;

    /// `color` vers `[v1]`, `anullsrc` vers `[a1]` : le plus petit graphe
    /// lançable.
    fn minimal() -> FilterGraph {
        let mut labels = Labels::default();
        let (video, audio): (VideoLabel, AudioLabel) = (labels.video(), labels.audio());
        let mut graph = FilterGraph::new((video, audio));
        graph.nodes.push(FilterNode::new(
            "color",
            [("s", "1920x1080")],
            [],
            [video.into()],
        ));
        graph.nodes.push(FilterNode::new(
            "anullsrc",
            [("r", "48000")],
            [],
            [audio.into()],
        ));
        graph
    }

    #[test]
    fn the_bands_follow_the_finished_picture_and_become_the_video_output() {
        let boxed = minimal().letterboxed((1080, 1920));
        assert_eq!(
            boxed.to_string(),
            "color=s=1920x1080[v1];anullsrc=r=48000[a1];\
             [v1]scale=w=1080:h=1920:force_original_aspect_ratio=decrease:force_divisible_by=2[v2];\
             [v2]pad=w=1080:h=1920:x=(ow-iw)/2:y=(oh-ih)/2:color=black[v3];\
             [v3]setsar=r=1[v4]"
        );
        assert!(boxed.validate().is_ok(), "la nouvelle sortie est écrite");
    }
}
