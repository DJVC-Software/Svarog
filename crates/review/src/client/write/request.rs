//! Les requêtes d'une écriture, dans la forme du fil (ADR 0007) : chaque
//! identifiant recopié tel que le serveur l'a écrit, chaque temps en
//! `"num/den"`, la forme exacte que le domaine lit, jamais par son
//! affichage. C'est aussi la seule forme que `seen` admet : recopiée de
//! l'horloge, tronquée au millième, une valeur intacte se lirait changée
//! (Écarts de SV-273).
//!
//! Le rognage part en mode `plain` et le fondu en `cross_fade` : ce sont
//! les seuls que la fenêtre propose (`domain/edit.rs`). Une insertion part
//! sans `ripple_all_tracks`, que l'outil tient alors pour faux : seule la
//! piste visée recule (SV-350). Un titre part de
//! même dans le seul style que la fenêtre pose, à la police qu'elle
//! dessine ([`LayerOp::Create`]) : blanc opaque, 64 pixels de l'image
//! rendue, lignes centrées, au centre de l'image, sans contour ni fond ;
//! la carte « Texte » l'habille ensuite (SV-423, `request/dress.rs`).
//!
//! Un clip retiré, sa vitesse et les réglages d'une piste (SV-364) partent
//! dans `setting.rs`.
//!
//! Une réplique corrigée part avec tous les sous-titres de sa langue
//! (SV-354), en clair, sous le mode et le style que `subtitles_get` a
//! rendus : `subtitles_set` remplace la piste entière, et une piste
//! réécrite autrement changerait ce qu'un rendu en fait.

use rmcp::model::{CallToolRequestParams, JsonObject};
use serde_json::Value;
use svarog_timeline::{Edge, TimeRange, Timecode};

use crate::client::read::LIMIT;
use crate::domain::{Glide, ItemId, Op, Rewrite, Seen, SubtitleMode, Times, TrackId, Watch};

/// Le corps d'un titre de la fenêtre, en pixels de l'image rendue.
const SIZE_PX: u16 = 64;
/// La couleur de ses glyphes : blanc opaque.
const COLOR: &str = "#ffffffff";

mod cutout;
mod dress;
mod layer;
mod master;
mod other;
mod playback;
mod recipe;
mod setting;
mod tracking;

use other::other;
pub(in crate::client) use setting::{add_track, leveled};

/// L'appel qui porte `op` : `timeline_edit`, ou l'un des outils que
/// [`other`] nomme.
pub(super) fn edit(op: &Op) -> CallToolRequestParams {
    if let Some(call) = other(op) {
        return call;
    }
    let arguments = match op {
        Op::Move { clip, track, at } => moved(clip, track, *at),
        Op::Trim {
            clip,
            edge,
            delta,
            seen,
        } => trim(clip, *edge, *delta, seen),
        Op::Glide {
            clip,
            glide,
            delta,
            seen,
        } => glided(clip, *glide, *delta, seen),
        Op::Split { track, at } => split(track, *at),
        Op::SplitAll { at } => fields([("op", text("split_all")), ("at", time(*at))]),
        // `placement` rend ces deux-là, et rien d'autre ne l'atteint.
        Op::Insert { .. } | Op::Overwrite { .. } => setting::placement(op).unwrap_or_default(),
        // `fade` rend celle-là, et rien d'autre ne l'atteint.
        Op::Fade { .. } => fade(op).unwrap_or_default(),
        Op::Unfade { track, at } => setting::unfade(track, *at),
        Op::Marker { at } => setting::marker(*at),
        Op::Scrap { clips, gap } => setting::scrap(clips, *gap),
        Op::Link { clips } => setting::link(clips),
        Op::Unlink { clip } => setting::unlink(clip),
        Op::Speed { .. } | Op::Sound { .. } | Op::Transform { .. } => setting::clipped(op),
        Op::Color { .. } | Op::Motion { .. } => setting::looked(op),
        Op::Picture { .. } | Op::Key { .. } | Op::Mask { .. } | Op::Added(..) => cutout::looked(op),
        Op::Steady(clip, steady) => cutout::steadied(clip, *steady),
        Op::Reverse { .. } | Op::Ramp { .. } | Op::Freeze { .. } => playback::timing(op),
        Op::RemoveTrack { track } => setting::remove_track(track),
        Op::SetTrack { track, setting } => setting::track(track, *setting),
        Op::Duck { track, duck } => setting::duck(track, duck.as_ref()),
        Op::Extract { range: span } => fields([("op", text("extract")), ("range", range(*span))]),
        Op::Follow { clip, tracking } => tracking::followed(clip, tracking),
        Op::Batch(ops) => batch(ops),
        // [`other`] a pris les autres.
        _ => JsonObject::new(),
    };
    CallToolRequestParams::new("timeline_edit").with_arguments(arguments)
}

/// Le clip `clip` posé en `at` sur la piste `track`.
fn moved(clip: &ItemId, track: &TrackId, at: Timecode) -> JsonObject {
    fields([
        ("op", text("move")),
        ("clip_id", text(&clip.0)),
        ("track_id", text(&track.0)),
        ("at", time(at)),
    ])
}

/// Le lot de `ops` : chacune écrite comme un appel seul de
/// `timeline_edit`, la seule forme que la fenêtre y met.
fn batch(ops: &[Op]) -> JsonObject {
    let written = ops
        .iter()
        .map(|op| Value::Object(edit(op).arguments.unwrap_or_default()));
    fields([("op", text("batch")), ("ops", written.collect())])
}

/// La coupe en `at` du clip que l'instant traverse sur la piste `track`.
fn split(track: &TrackId, at: Timecode) -> JsonObject {
    fields([
        ("op", text("split")),
        ("track_id", text(&track.0)),
        ("at", time(at)),
    ])
}

/// `subtitles_set` : le texte de `rewrite` en clair, sous sa langue, son
/// mode et, incrustés, son style.
pub(in crate::client) fn subtitles(rewrite: &Rewrite) -> CallToolRequestParams {
    let mode = match rewrite.track.mode {
        SubtitleMode::Sidecar => "sidecar",
        SubtitleMode::BurnIn => "burn_in",
    };
    let mut arguments = fields([
        ("language", text(&rewrite.language)),
        ("mode", text(mode)),
        ("srt", text(&rewrite.srt)),
    ]);
    if let Some(style) = &rewrite.track.style {
        let mut written = fields([
            ("font", text(&style.font)),
            ("size", Value::from(style.size)),
            ("margin", Value::from(style.margin)),
        ]);
        if let Some(preset) = &style.preset {
            written.insert("preset".to_owned(), text(preset));
        }
        if let Some(karaoke) = &style.karaoke {
            written.insert("karaoke".to_owned(), dress::highlight(karaoke));
        }
        // Recopiées telles quelles : une correction ne perd pas les
        // hauteurs que `fix` ou la fenêtre ont posées (SV-486).
        if !style.positions.is_empty() {
            written.insert("positions".to_owned(), dress::heights(&style.positions));
        }
        arguments.insert("style".to_owned(), Value::Object(written));
    }
    CallToolRequestParams::new("subtitles_set").with_arguments(arguments)
}

/// Le style d'un titre neuf, à la police `family`.
fn style(family: &str) -> Value {
    Value::Object(fields([
        ("font_family", text(family)),
        ("size_px", Value::from(SIZE_PX)),
        ("color", text(COLOR)),
        ("align", text("center")),
    ]))
}

/// `set_transition` : la transition de `Op::Fade`, sa forme et sa durée
/// sur sa coupe ; `None` pour toute autre opération.
fn fade(op: &Op) -> Option<JsonObject> {
    let Op::Fade {
        track,
        at,
        duration,
        kind,
    } = op
    else {
        return None;
    };
    Some(fields([
        ("op", text("set_transition")),
        ("track_id", text(&track.0)),
        ("at", time(*at)),
        ("kind", setting::shape(*kind)),
        ("duration", time(*duration)),
    ]))
}

/// `tool`, l'annulation ou le rétablissement d'un pas, sans argument.
fn walk(tool: &'static str) -> CallToolRequestParams {
    CallToolRequestParams::new(tool).with_arguments(JsonObject::new())
}

/// Le rognage `plain` de la borne `edge` de `clip`, de `delta`, et ce que
/// la scène en a lu.
fn trim(clip: &ItemId, edge: Edge, delta: Timecode, seen: &Seen) -> JsonObject {
    let mut trim = fields([
        ("op", text("trim")),
        ("clip_id", text(&clip.0)),
        ("edge", text(side(edge))),
        ("delta", time(delta)),
        ("mode", text("plain")),
    ]);
    trim.insert("seen".to_owned(), read(seen));
    trim
}

/// `slip` ou `slide` du clip `clip`, de `delta`, sous ce que la scène a
/// lu (SV-468).
fn glided(clip: &ItemId, glide: Glide, delta: Timecode, seen: &Seen) -> JsonObject {
    let name = match glide {
        Glide::Slip => "slip",
        Glide::Slide => "slide",
    };
    let mut glided = fields([
        ("op", text(name)),
        ("clip_id", text(&clip.0)),
        ("delta", time(delta)),
    ]);
    glided.insert("seen".to_owned(), read(seen));
    glided
}

/// `seen` : les quatre valeurs du clip, et dans `links` celles de chacun
/// des autres membres de son groupe, nommé par son identifiant ; `links`
/// vide hors groupe, ce que le serveur lit comme absent.
fn read(seen: &Seen) -> Value {
    let links = seen.links.iter().map(|(member, times)| {
        let mut link = values(times);
        link.insert("clip_id".to_owned(), text(&member.0));
        Value::Object(link)
    });
    let mut read = values(&seen.clip);
    read.insert("links".to_owned(), links.collect());
    Value::Object(read)
}

/// Les quatre valeurs d'un clip lu, sous les noms de son entrée dans
/// `timeline_inspect`.
fn values(times: &Times) -> JsonObject {
    let source = fields([
        ("start", time(times.source.start())),
        ("duration", time(times.source.duration())),
    ]);
    fields([
        ("position", time(times.span.start())),
        ("duration", time(times.span.duration())),
        ("source", Value::Object(source)),
    ])
}

/// `timeline_inspect` sur la piste et l'intervalle de `watch`.
pub(super) fn watch(watch: &Watch) -> CallToolRequestParams {
    let arguments = fields([
        ("track_id", text(&watch.track.0)),
        ("range", range(watch.range)),
        ("limit", Value::from(LIMIT)),
    ]);
    CallToolRequestParams::new("timeline_inspect").with_arguments(arguments)
}

/// Un intervalle, par les deux bornes que le serveur lit : la fin, qu'il
/// calcule, n'est jamais écrite.
fn range(span: TimeRange) -> Value {
    Value::Object(fields([
        ("start", time(span.start())),
        ("duration", time(span.duration())),
    ]))
}

/// `project_save`, qui ne prend rien : après un geste, et après la
/// création d'un projet neuf (`client/create.rs`).
pub(in crate::client) fn save() -> CallToolRequestParams {
    CallToolRequestParams::new("project_save").with_arguments(JsonObject::new())
}

fn fields<const N: usize>(pairs: [(&str, Value); N]) -> JsonObject {
    pairs
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

fn text(value: &str) -> Value {
    Value::from(value)
}

fn time(at: Timecode) -> Value {
    Value::from(format!("{}/{}", at.num(), at.den()))
}

/// Le nom de la borne sur le fil.
const fn side(edge: Edge) -> &'static str {
    match edge {
        Edge::In => "in",
        Edge::Out => "out",
    }
}
