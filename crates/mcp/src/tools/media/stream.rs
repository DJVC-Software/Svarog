//! Les flux d'un média, dans la forme que l'ADR 0007 impose : un objet par
//! flux, sa sorte en chaîne `snake_case` sous `kind`, et les champs que
//! cette sorte porte.
//!
//! Le domaine sérialise ses flux sous le nom de leur variante — `Video`,
//! `Audio`, `Subtitle` — parce que c'est le fichier de projet qui les
//! relit (SV-053). L'agent, lui, lit des énumérations en `snake_case` : la
//! traduction est ici, un `match` sans joker, pour qu'une sorte nouvelle
//! ne compile pas sans son nom.

use serde_json::{Value, json};
use svarog_media::{ColorInfo, ColorRange, MediaInfo, Stream};

/// Les flux, dans l'ordre du conteneur — celui que `-map 0:v:0` compte.
pub(super) fn streams(info: &MediaInfo) -> Vec<Value> {
    info.streams.iter().map(stream).collect()
}

/// Un flux : sa sorte, et ce que le moteur en sait.
fn stream(stream: &Stream) -> Value {
    match stream {
        Stream::Video {
            codec,
            width,
            height,
            frame_rate,
            pixel_format,
            color,
        } => json!({
            "kind": "video",
            "codec": codec,
            "width": width,
            "height": height,
            "frame_rate": frame_rate,
            "pixel_format": pixel_format,
            "color": color.as_ref().map(colors),
        }),
        Stream::Audio {
            codec,
            sample_rate,
            channels,
            layout,
            language,
        } => json!({
            "kind": "audio",
            "codec": codec,
            "sample_rate": sample_rate,
            "channels": channels,
            "layout": layout,
            "language": language,
        }),
        Stream::Subtitle { codec, language } => json!({
            "kind": "subtitle",
            "codec": codec,
            "language": language,
        }),
    }
}

/// Les étiquettes de couleur, par les noms de l'ITU-T H.273 que le domaine
/// porte ; chaque champ est `null` quand le flux ne l'étiquette pas.
fn colors(color: &ColorInfo) -> Value {
    json!({
        "primaries": color.primaries,
        "transfer": color.transfer,
        "matrix": color.matrix,
        "range": color.range.map(range),
    })
}

/// La plage des valeurs, en `snake_case`.
fn range(range: ColorRange) -> &'static str {
    match range {
        ColorRange::Limited => "limited",
        ColorRange::Full => "full",
    }
}
