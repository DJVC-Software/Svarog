//! L'étage du master (SV-475) : le gain qui amène le mix à sa cible de
//! sonie, puis le limiteur qui tient ses crêtes vraies sous le plafond,
//! posés derrière le graphe compilé, sur sa sortie audio.
//!
//! ```text
//! [a1]volume=volume=-5.80dB[a2];[a2]aresample=sample_rate=192000[a3];
//! [a3]alimiter=limit=0.8810:attack=5:release=50:level=0:latency=1[a4];
//! [a4]aresample=sample_rate=48000[a5]
//! ```
//!
//! **Derrière, pas dedans**, comme les bandes (`letterbox.rs`) : le
//! master voit le mix fini, et le gain se calcule sur lui
//! (`ffmpeg/master.rs`).
//!
//! **Le limiteur lit le son suréchantillonné quatre fois** : une crête
//! vraie se forme entre deux échantillons, et `alimiter` ne voit que les
//! échantillons. À 192 kHz, ce qui tombe entre deux échantillons à 48 kHz
//! devient un échantillon qu'il retient. `level=0` coupe sa remise à
//! niveau automatique, qui pousserait tout le mix au plafond ;
//! `latency=1` compense son anticipation de 5 ms, sans quoi le son
//! retarderait sur l'image.

use super::{FilterGraph, FilterNode};

/// Le suréchantillonnage du limiteur.
const OVERSAMPLED: &str = "192000";
/// La cadence de la sortie audio du graphe.
const RATE: &str = "48000";
/// Le plus bas plafond qu'`alimiter` accepte : −24 dB.
const LOWEST_LIMIT: f64 = 0.0625;

/// L'étage du master tel qu'il s'écrit dans le graphe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stage {
    /// Le gain, en centièmes de dB ; `0` n'écrit aucun nœud.
    pub(crate) gain: i32,
    /// Le plafond du limiteur, en centièmes de dBTP ; `None`, aucun
    /// limiteur.
    pub(crate) ceiling: Option<i32>,
}

impl FilterGraph {
    /// Ce graphe, sa sortie audio passée par `stage`.
    #[must_use]
    pub(crate) fn mastered(mut self, stage: Stage) -> Self {
        let mut labels = self.labels();
        let mut last = self.outputs.1;
        let mut push = |graph: &mut Self, name: &str, args: Vec<(&str, String)>| {
            let next = labels.audio();
            graph
                .nodes
                .push(FilterNode::new(name, args, [last.into()], [next.into()]));
            last = next;
        };
        if stage.gain != 0 {
            push(&mut self, "volume", vec![("volume", decibels(stage.gain))]);
        }
        if let Some(ceiling) = stage.ceiling {
            let rate = |rate: &str| vec![("sample_rate", rate.to_owned())];
            push(&mut self, "aresample", rate(OVERSAMPLED));
            push(&mut self, "alimiter", limiter(ceiling));
            push(&mut self, "aresample", rate(RATE));
        }
        self.outputs.1 = last;
        self
    }
}

/// Les options du limiteur au plafond `ceiling`, en centièmes de dBTP.
fn limiter(ceiling: i32) -> Vec<(&'static str, String)> {
    let limit = linear(ceiling).clamp(LOWEST_LIMIT, 1.0);
    vec![
        ("limit", format!("{limit:.4}")),
        ("attack", "5".to_owned()),
        ("release", "50".to_owned()),
        ("level", "0".to_owned()),
        ("latency", "1".to_owned()),
    ]
}

/// `hundredths` centièmes de dB en amplitude.
pub(crate) fn linear(hundredths: i32) -> f64 {
    10f64.powf(f64::from(hundredths) / 2000.0)
}

/// `hundredths` centièmes de dB, écrits comme `volume` les lit.
fn decibels(hundredths: i32) -> String {
    let sign = if hundredths < 0 { "-" } else { "" };
    let magnitude = hundredths.unsigned_abs();
    format!("{sign}{}.{:02}dB", magnitude / 100, magnitude % 100)
}

#[cfg(test)]
mod tests {
    use super::super::{AudioLabel, Labels, VideoLabel};
    use super::*;

    /// `color` vers `[v1]`, `anullsrc` vers `[a1]`.
    fn minimal() -> FilterGraph {
        let mut labels = Labels::default();
        let (video, audio): (VideoLabel, AudioLabel) = (labels.video(), labels.audio());
        let mut graph = FilterGraph::new((video, audio));
        graph
            .nodes
            .push(FilterNode::new("color", [("s", "8x8")], [], [video.into()]));
        graph.nodes.push(FilterNode::new(
            "anullsrc",
            [("r", "48000")],
            [],
            [audio.into()],
        ));
        graph
    }

    #[test]
    fn the_gain_then_the_oversampled_limiter_become_the_audio_output() {
        let stage = Stage {
            gain: -580,
            ceiling: Some(-110),
        };
        let mastered = minimal().mastered(stage);
        assert_eq!(
            mastered.to_string(),
            "color=s=8x8[v1];anullsrc=r=48000[a1];[a1]volume=volume=-5.80dB[a2];\
             [a2]aresample=sample_rate=192000[a3];\
             [a3]alimiter=limit=0.8810:attack=5:release=50:level=0:latency=1[a4];\
             [a4]aresample=sample_rate=48000[a5]"
        );
        assert!(mastered.validate().is_ok(), "la nouvelle sortie est écrite");
    }

    #[test]
    fn a_gain_alone_writes_no_limiter_and_no_gain_writes_no_volume() {
        let louder = minimal().mastered(Stage {
            gain: 1_205,
            ceiling: None,
        });
        assert!(
            louder
                .to_string()
                .ends_with("[a1]volume=volume=12.05dB[a2]")
        );
        let unchanged = minimal().mastered(Stage {
            gain: 0,
            ceiling: None,
        });
        assert_eq!(unchanged, minimal());
    }
}
