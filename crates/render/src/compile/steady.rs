//! La stabilisation d'un clip (SV-522) : `vidstabtransform` posé sur le
//! flux de son fichier, avant tout le reste de la branche.
//!
//! ```text
//! [N:v:0]vidstabtransform=input=…/clé.trf:smoothing=15:crop=black:optzoom=1[v2];
//! [v2]trim=start=S:end=E[v3];…
//! ```
//!
//! **Avant `trim`, jamais après.** L'analyse numérote les trames depuis
//! le début du média, et le filtre lit ses transformations dans l'ordre
//! des trames qu'il reçoit : il doit voir la première. Chaque branche
//! ouvre son fichier depuis le début (`clip.rs`, aucun `-ss`), si bien
//! que la trame reçue en `n`-ième est la `n`-ième du média.
//!
//! **Un proxy est ramené à la taille de la source.** L'analyse compte en
//! pixels de la source ; l'aperçu lit parfois le proxy 540p d'un index
//! présenté, de mêmes trames mais plus petites. Un `scale` à la taille
//! sondée le remet à l'échelle des transformations, et la suite de la
//! branche le recadre dans la timeline comme d'habitude.
//!
//! **Sans analyse, rien.** Tant que l'index ne nomme pas de fichier pour
//! ce média et cette force, la branche est celle d'un clip non
//! stabilisé : c'est ce que la lecture montre en attendant l'analyse, et
//! l'export est refusé plus haut, par le serveur, qui sait pourquoi.

use svarog_media::Stream;
use svarog_timeline::{Clip, Edges};

use crate::graph::VideoLabel;

use super::Builder;

impl Builder<'_> {
    /// `source`, le flux vidéo du fichier de `clip`, stabilisé si le clip
    /// le demande et que son analyse est là.
    pub(super) fn steadied(&mut self, clip: &Clip, source: VideoLabel) -> VideoLabel {
        let steady = clip.stabilization;
        if !steady.enabled {
            return source;
        }
        let media = self.assets.media;
        let Some(transforms) = media.steadied(clip.media, steady.shakiness.value()) else {
            return source;
        };
        let transforms = transforms.to_owned();
        let sized = match media.is_presented().then(|| size_of(self, clip)).flatten() {
            Some((w, h)) => self.video_node("scale", [("w", w), ("h", h)], source),
            None => source,
        };
        let crop = match steady.edges {
            Edges::Black => "black",
            Edges::Keep => "keep",
        };
        let args = [
            ("input", transforms),
            ("smoothing", steady.smoothing.value().to_string()),
            ("crop", crop.to_owned()),
            ("optzoom", u8::from(steady.zoom).to_string()),
        ];
        self.video_node("vidstabtransform", args, sized)
    }
}

/// La taille sondée de l'image de la source de `clip`, en texte.
fn size_of(builder: &Builder<'_>, clip: &Clip) -> Option<(String, String)> {
    let entry = builder.assets.media.entry(clip.media)?;
    entry.info.streams.iter().find_map(|stream| match stream {
        Stream::Video { width, height, .. } => Some((width.to_string(), height.to_string())),
        _ => None,
    })
}
