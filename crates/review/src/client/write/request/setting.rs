//! Les requêtes d'un clip retiré, de sa vitesse, d'une piste ajoutée ou
//! réglée (SV-364), et d'un marqueur posé au clavier (SV-398), dans la
//! forme du fil de `timeline_edit`, et d'un clip inséré ou collé (SV-350,
//! SV-399). Hors de `request.rs`, qu'elles feraient passer 300 lignes.
//!
//! **Un clip se retire par la forme de sélection**, `ripple_delete_clips`
//! ou `lift_clips`, d'un ou de plusieurs identifiants (SV-399), et non par `ripple_delete` ou
//! `lift` : celles-ci nomment une piste, et `lift` un intervalle, que la
//! fenêtre devrait relire du clip et garder ; le serveur juge le clip
//! qu'il porte au moment d'écrire.
//!
//! **Une vitesse part en fraction `"num/den"`**, la forme exacte que le
//! domaine lit, jamais par son affichage (`domain/edit/speed.rs`).

use rmcp::model::{CallToolRequestParams, JsonObject};
use serde_json::Value;
use svarog_timeline::{
    ClipSound, ColorGrade, Motion, Ratio, TimeRange, Timecode, TrackKind, Transform, TransitionKind,
};

use super::{fields, text, time};
use crate::domain::{Ducking, Gap, ItemId, Op, ShapeName, TrackId, TrackSetting};

/// Le libellé d'un marqueur posé au clavier (SV-398).
const MARKER: &str = "Marqueur";

/// Le marqueur en `at` que M pose : un libellé et une couleur fixes, que
/// l'agent remplace ensuite s'il le faut ; jaune, la teinte que la
/// règle distingue le mieux de la tête de lecture.
pub(super) fn marker(at: Timecode) -> JsonObject {
    fields([
        ("op", text("set_marker")),
        ("at", time(at)),
        ("label", text(MARKER)),
        ("color", text("yellow")),
    ])
}

/// Le retrait des clips `clips`, leurs trous refermés ou laissés selon
/// `gap`, en un seul pas.
pub(super) fn scrap(clips: &[ItemId], gap: Gap) -> JsonObject {
    let op = match gap {
        Gap::Close => "ripple_delete_clips",
        Gap::Leave => "lift_clips",
    };
    fields([("op", text(op)), ("clip_ids", ids(clips))])
}

/// Le groupe de liens de `clips`.
pub(super) fn link(clips: &[ItemId]) -> JsonObject {
    fields([("op", text("link")), ("clip_ids", ids(clips))])
}

/// Le clip `clip` sorti de son groupe de liens.
pub(super) fn unlink(clip: &ItemId) -> JsonObject {
    fields([("op", text("unlink")), ("clip_id", text(&clip.0))])
}

/// Les identifiants de `clips`, tels que le serveur les a écrits.
pub(super) fn ids(clips: &[ItemId]) -> Value {
    clips.iter().map(|clip| text(&clip.0)).collect()
}

/// La vitesse `speed` du clip `clip`.
fn speed(clip: &ItemId, speed: Ratio) -> JsonObject {
    let speed = format!("{}/{}", speed.num(), speed.den());
    fields([
        ("op", text("set_clip")),
        ("clip_id", text(&clip.0)),
        ("speed", text(&speed)),
    ])
}

/// Le réglage `sound` du clip `clip`, son seul champ : un volume en
/// centièmes, un fondu en fraction `"num/den"` de secondes.
fn sound(clip: &ItemId, sound: ClipSound) -> JsonObject {
    let fraction = |time: Timecode| text(&format!("{}/{}", time.num(), time.den()));
    let changed = match sound {
        ClipSound::Volume(volume) => ("volume", Value::from(volume.percent())),
        ClipSound::FadeIn(fade) => ("fade_in", fraction(fade)),
        ClipSound::FadeOut(fade) => ("fade_out", fraction(fade)),
        ClipSound::Pan(pan) => ("pan", Value::from(pan.value())),
        // Entiers, comme la transformation : le serveur garde les membres
        // absents, mais la fenêtre sait ce qu'elle veut entendre.
        ClipSound::Effects(effects) => ("effects", serde_json::json!(effects)),
    };
    fields([
        ("op", text("set_clip")),
        ("clip_id", text(&clip.0)),
        changed,
    ])
}

/// La transformation `transform` du clip `clip` (SV-396), écrite entière :
/// le serveur garde les membres absents, mais la fenêtre sait ce qu'elle
/// veut voir, et un objet entier ne dépend d'aucune relecture. Le mode
/// de fusion (SV-521) s'écrit même normal, que le fichier tait : sans
/// lui, revenir au normal garderait le mode d'avant.
fn transform(clip: &ItemId, transform: &Transform) -> JsonObject {
    let mut written = serde_json::json!(transform);
    if let Some(members) = written.as_object_mut() {
        members.insert("blend".to_owned(), serde_json::json!(transform.blend));
    }
    fields([
        ("op", text("set_clip")),
        ("clip_id", text(&clip.0)),
        ("transform", written),
    ])
}

/// La vitesse, le son ou la transformation d'un clip que `op` écrit ;
/// rien pour une autre opération, que `request.rs` ne mène pas ici.
pub(super) fn clipped(op: &Op) -> JsonObject {
    match op {
        Op::Speed { clip, speed } => self::speed(clip, *speed),
        Op::Sound { clip, sound } => self::sound(clip, *sound),
        Op::Transform { clip, transform } => self::transform(clip, transform),
        _ => JsonObject::new(),
    }
}

/// La couleur ou les mouvements que `op` écrit ; rien pour une autre
/// opération.
pub(super) fn looked(op: &Op) -> JsonObject {
    match op {
        Op::Color { clip, color } => self::color(clip, *color),
        Op::Motion { clip, motion } => self::motion(clip, motion),
        _ => JsonObject::new(),
    }
}

/// La correction de couleur `color` du clip `clip` (SV-397), écrite
/// entière pour la même raison que la transformation.
fn color(clip: &ItemId, color: ColorGrade) -> JsonObject {
    fields([
        ("op", text("set_clip")),
        ("clip_id", text(&clip.0)),
        ("color", serde_json::json!(color)),
    ])
}

/// Les mouvements de caméra `motion` du clip `clip` (SV-431), écrits
/// entiers : chaque membre nommé, une liste vide ou une pulsation sans
/// instant pour ce qui n'y est plus.
fn motion(clip: &ItemId, motion: &Motion) -> JsonObject {
    let pulse = motion.pulse.as_ref().map_or_else(
        || serde_json::json!({ "at": [] }),
        |pulse| serde_json::json!(pulse),
    );
    let written = serde_json::json!({
        "punch": motion.punch,
        "shake": motion.shake,
        "pulse": pulse,
    });
    fields([
        ("op", text("set_clip")),
        ("clip_id", text(&clip.0)),
        ("motion", written),
    ])
}

/// Le retrait de la piste `track`, avec ce qu'elle porte.
pub(super) fn remove_track(track: &TrackId) -> JsonObject {
    fields([("op", text("remove_track")), ("track_id", text(&track.0))])
}

/// Le réglage `setting` de la piste `track`, son seul champ.
pub(super) fn track(track: &TrackId, setting: TrackSetting) -> JsonObject {
    let changed = match setting {
        TrackSetting::Muted(muted) => ("muted", Value::Bool(muted)),
        TrackSetting::Locked(locked) => ("locked", Value::Bool(locked)),
        TrackSetting::Volume(volume) => ("volume", Value::from(volume)),
        TrackSetting::Solo(solo) => ("solo", Value::Bool(solo)),
        TrackSetting::Pan(pan) => ("pan", Value::from(pan)),
        TrackSetting::Guide(guide) => ("guide", Value::Bool(guide)),
    };
    fields([
        ("op", text("set_track")),
        ("track_id", text(&track.0)),
        changed,
    ])
}

/// Le ducking `duck` de la piste `track`, ou son retrait (`depth: 0`).
pub(super) fn duck(track: &TrackId, duck: Option<&Ducking>) -> JsonObject {
    let duck = duck.map_or_else(
        || serde_json::json!({ "depth": 0 }),
        |duck| serde_json::json!({ "under": duck.under.0, "depth": duck.depth }),
    );
    fields([
        ("op", text("set_track")),
        ("track_id", text(&track.0)),
        ("duck", duck),
    ])
}

/// `media_analyze` op `loudness` du média `media` sur `source`, la
/// mesure qu'un clip normalisé demande d'abord (SV-414) : `write.rs` en
/// tire le volume qui part ensuite.
pub(super) fn loudness(media: &str, source: TimeRange) -> CallToolRequestParams {
    let range = fields([
        ("start", time(source.start())),
        ("duration", time(source.duration())),
    ]);
    let arguments = fields([
        ("op", text("loudness")),
        ("media_id", text(media)),
        ("range", Value::Object(range)),
    ]);
    CallToolRequestParams::new("media_analyze").with_arguments(arguments)
}

/// `timeline_edit` du volume `percent` du clip `clip`, celui qu'un clip
/// normalisé prend une fois mesuré.
pub(in crate::client) fn leveled(clip: &ItemId, percent: u16) -> CallToolRequestParams {
    let arguments = fields([
        ("op", text("set_clip")),
        ("clip_id", text(&clip.0)),
        ("volume", Value::from(percent)),
    ]);
    CallToolRequestParams::new("timeline_edit").with_arguments(arguments)
}

/// `add_track` : une piste vide de nature `kind`, sous `name`, après les
/// autres ; celles d'un projet neuf aussi (`client/create.rs`).
pub(in crate::client) fn add_track(kind: TrackKind, name: &str) -> CallToolRequestParams {
    let kind = match kind {
        TrackKind::Video => "video",
        TrackKind::Audio => "audio",
        TrackKind::Subtitle => "subtitle",
        TrackKind::Text => "text",
    };
    let arguments = fields([
        ("op", text("add_track")),
        ("kind", text(kind)),
        ("name", text(name)),
    ]);
    CallToolRequestParams::new("timeline_edit").with_arguments(arguments)
}

/// L'insertion ou l'écrasement que `op` porte ; `None` pour toute autre
/// opération. L'écrasement, le collage de SV-399, pose comme l'insertion
/// sous l'autre nom : rien ne recule, ce qu'il recouvre est rogné.
pub(super) fn placement(op: &Op) -> Option<JsonObject> {
    let (name, track, at, media, source) = match op {
        Op::Insert {
            track,
            at,
            media,
            source,
        } => ("insert", track, at, media, source),
        Op::Overwrite {
            track,
            at,
            media,
            source,
        } => ("overwrite", track, at, media, source),
        _ => return None,
    };
    let mut placed = insert(track, *at, media, *source);
    placed.insert("op".to_owned(), text(name));
    Some(placed)
}

/// L'insertion du média `media` sur la piste `track` en `at`, lu sur
/// `source`.
fn insert(track: &TrackId, at: Timecode, media: &str, source: TimeRange) -> JsonObject {
    let source = fields([
        ("media_id", text(media)),
        ("start", time(source.start())),
        ("duration", time(source.duration())),
    ]);
    fields([
        ("op", text("insert")),
        ("track_id", text(&track.0)),
        ("at", time(at)),
        ("source", Value::Object(source)),
    ])
}

/// Le retrait du fondu de la coupe `at` de la piste `track` (SV-400).
pub(super) fn unfade(track: &TrackId, at: Timecode) -> JsonObject {
    fields([
        ("op", text("remove_transition")),
        ("track_id", text(&track.0)),
        ("at", time(at)),
    ])
}

/// La forme `kind` sous son mot du fil (SV-444), par la table qui la lit
/// (`domain/scene/page/shape.rs`) : une seule écriture des vingt-trois mots.
pub(super) fn shape(kind: TransitionKind) -> Value {
    #[derive(serde::Serialize)]
    struct Shape(#[serde(with = "ShapeName")] TransitionKind);
    serde_json::to_value(Shape(kind)).unwrap_or(Value::Null)
}
