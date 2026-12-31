//! L'index des médias que les tests du compilateur donnent à
//! [`compile`](crate::compile()), écrit en JSON et relu par l'index
//! lui-même : la seule entrée hors du crate `media` qui n'ait aucun
//! fichier à sonder. L'index ne revérifie rien à la relecture.

use std::error::Error as StdError;

use svarog_media::MediaIndex;
use svarog_timeline::{MediaId, Timeline};

use super::clips;

/// Les dimensions qu'un média porte quand rien ne les dit.
const SOURCE: (u32, u32) = (320, 240);

/// Le flux vidéo d'un média de `width × height` à 25 i/s.
fn video_stream((width, height): (u32, u32)) -> String {
    format!(
        concat!(
            r#"{{"Video":{{"codec":"h264","width":{width},"height":{height},"#,
            r#""frame_rate":"25/1","pixel_format":"yuv420p","color":null}}}}"#
        ),
        width = width,
        height = height
    )
}

/// Le flux audio d'un média qui sonne : `channels` canaux à 48 kHz.
fn audio_stream(channels: u8) -> String {
    format!(
        concat!(
            r#",{{"Audio":{{"codec":"aac","sample_rate":48000,"channels":{channels},"#,
            r#""layout":null,"language":null}}}}"#
        ),
        channels = channels
    )
}

/// Chaque média sous son chemin, sondé comme une vidéo 320 × 240 à
/// 25 i/s de 10 s avec ses canaux audio — `0` pour un média muet ; le
/// condensé importe peu, rien ne le relit.
pub(crate) fn index(medias: &[(MediaId, &str, u8)]) -> Result<MediaIndex, Box<dyn StdError>> {
    index_sized(medias, SOURCE)
}

/// Le même index, ses médias sondés en `resolution`.
///
/// Les lignes de la source décident de ce qu'un proxy montre (SV-287,
/// `media/src/index/proxy_view.rs`) : une entrée de 240 lignes n'en tire
/// jamais un proxy qui couvre un cadre 1080p, et une épreuve d'aperçu
/// par proxy n'aurait rien à mesurer sur celle-là.
pub(crate) fn index_sized(
    medias: &[(MediaId, &str, u8)],
    resolution: (u32, u32),
) -> Result<MediaIndex, Box<dyn StdError>> {
    let digest = "0".repeat(64);
    let video = video_stream(resolution);
    let mut entries = Vec::with_capacity(medias.len());
    for (id, path, channels) in medias {
        let sound = if *channels == 0 {
            String::new()
        } else {
            audio_stream(*channels)
        };
        // Un identifiant s'écrit comme son entier ; en clé d'objet, il
        // passe entre guillemets.
        entries.push(format!(
            concat!(
                r#""{id}":{{"path":"{path}","fingerprint":{{"size":1,"head":"{digest}","#,
                r#""tail":"{digest}","duration":"10/1"}},"info":{{"container":"mov,mp4","#,
                r#""duration":"10/1","streams":[{video}{sound}]}},"proxy":null,"#,
                r#""imported_at":0}}"#
            ),
            id = serde_json::to_string(id)?,
            path = path,
            digest = digest,
            video = video,
            sound = sound
        ));
    }
    let json = format!(r#"{{"entries":{{{}}}}}"#, entries.join(","));
    Ok(serde_json::from_str(&json)?)
}

/// L'index qui nomme `a.mp4`, `b.mp4`… pour les médias de `timeline`,
/// dans l'ordre des clips, tous muets : le son a son propre fichier de
/// tests, et les graphes d'ailleurs n'en portent pas.
pub(crate) fn index_for(timeline: &Timeline) -> Result<MediaIndex, Box<dyn StdError>> {
    named(timeline, 0)
}

/// Le même index, ses médias **sonnants**.
///
/// Sans son, aucune piste ne sonne et le compilateur n'écrit aucun
/// `concat` audio : une assertion sur la forme de la passe son n'y
/// mesurerait rien (`compile/concat.rs`).
pub(in crate::compile) fn sounding_for(
    timeline: &Timeline,
) -> Result<MediaIndex, Box<dyn StdError>> {
    named(timeline, 2)
}

/// Les médias de `timeline`, nommés dans l'ordre des clips, avec
/// `channels` canaux chacun.
fn named(timeline: &Timeline, channels: u8) -> Result<MediaIndex, Box<dyn StdError>> {
    let names = ["a.mp4", "b.mp4", "c.mp4", "d.mp4"];
    let medias: Vec<(MediaId, &str, u8)> = clips(timeline)?
        .iter()
        .zip(names)
        .map(|(clip, name)| (clip.media, name, channels))
        .collect();
    index(&medias)
}
