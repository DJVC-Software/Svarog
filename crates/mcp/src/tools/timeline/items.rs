//! La forme de chaque élément rendu par `timeline_inspect`.
//!
//! Les identifiants sont des chaînes décimales et les énumérations des
//! chaînes `snake_case` (ADR 0007) : les `match` qui les nomment n'ont pas
//! de joker, pour qu'une nature de piste, une forme de fondu ou une couleur
//! nouvelle ne compile pas sans son nom. Chaque champ de temps s'écrit deux
//! fois, et un intervalle porte sa borne de fin calculée ; une vitesse
//! s'écrit une fois, en fraction.

use serde_json::{Map, Value, json};
use svarog_timeline::{
    Animated, Clip, LinkGroupId, Marker, MarkerColor, Mask, Motion, TextLayer, Timecode, TrackId,
    TrackKind, Transform, Transition, TransitionKind, VideoEffects,
};

use crate::error::{ToolError, text};
use crate::tools::text_layer::placed_style;
use crate::tools::time;

/// Un clip : ce que le ticket nomme — identifiant, média, source, position,
/// durée — et la fin de l'intervalle qu'il occupe, que l'ADR 0007 ajoute ;
/// puis s'il sort au rendu, sa vitesse, son volume et ses deux fondus
/// (SV-391), la transformation et la couleur de son image entières,
/// absentes quand elles sont neutres (SV-396, SV-397), et le groupe de liens `group` qui le porte (SV-268).
///
/// La vitesse est une fraction sans `_display`, comme une cadence (ADR 0007
/// § Temps). `link_group_id` est nul hors groupe : deux clips liés portent
/// le même, et c'est ce qu'une interface lit pour savoir qu'un glissé de
/// l'un déplace l'autre (`move_clip`, `split`, `slide`).
///
/// # Errors
///
/// `zero_speed` ou `overflow` si le clip n'a pas d'intervalle sur sa piste :
/// aucun clip posé n'est dans ce cas, chaque écriture l'ayant calculé avant
/// de poser.
pub(super) fn clip(
    track: TrackId,
    clip: &Clip,
    group: Option<LinkGroupId>,
) -> Result<Value, ToolError> {
    let range = clip.timeline_range()?;
    let mut fields = Map::new();
    fields.insert("id".to_owned(), text(clip.id));
    fields.insert("track_id".to_owned(), text(track));
    fields.insert("media_id".to_owned(), text(clip.media));
    fields.insert("source".to_owned(), time::interval(clip.source));
    time::write(&mut fields, "position", clip.position);
    time::write(&mut fields, "duration", range.duration());
    time::write(&mut fields, "end", range.end());
    fields.insert("enabled".to_owned(), json!(clip.enabled));
    fields.insert("speed".to_owned(), json!(clip.speed));
    fields.insert("volume".to_owned(), json!(clip.volume));
    time::write(&mut fields, "fade_in", clip.fade_in);
    time::write(&mut fields, "fade_out", clip.fade_out);
    fields.insert("pan".to_owned(), json!(clip.pan));
    looks(&mut fields, clip);
    // `text` d'un `None` écrirait la chaîne `"null"` : l'absence se dit
    // avant lui.
    fields.insert("link_group_id".to_owned(), group.map_or(Value::Null, text));
    Ok(Value::Object(fields))
}

/// Ce que `clip` fait de son image et de son son hors du neutre, dans
/// `fields` : neutres, ces champs se taisent, comme au fichier — cent
/// clips aux objets entiers dépasseraient le budget d'une page
/// (`budget.rs`).
fn looks(fields: &mut Map<String, Value>, clip: &Clip) {
    if !clip.transform.is_identity() {
        fields.insert("transform".to_owned(), transform(&clip.transform));
    }
    if !clip.color.is_neutral() {
        fields.insert("color".to_owned(), json!(clip.color));
    }
    let picture = VideoEffects {
        key: None,
        mask: None,
        ..clip.video_effects.clone()
    };
    if !clip.effects.is_neutral() || !picture.is_neutral() {
        fields.insert("effects".to_owned(), effects(clip, &picture));
    }
    // L'incrustation et le masque (SV-447), sous les noms où `set_clip`
    // les reçoit.
    if let Some(key) = clip.video_effects.key {
        fields.insert("key".to_owned(), json!(key));
    }
    if let Some(mask) = &clip.video_effects.mask {
        fields.insert("mask".to_owned(), cutout(mask));
    }
    if !clip.motion.is_still() {
        fields.insert("motion".to_owned(), motion(&clip.motion));
    }
    // Le sens et l'arrêt sur image (SV-428), dits seulement s'ils y sont.
    if clip.reverse {
        fields.insert("reverse".to_owned(), json!(true));
    }
    if clip.freeze {
        fields.insert("freeze".to_owned(), json!(true));
    }
    added(fields, clip);
}

/// Les effets d'extension (SV-510) et la stabilisation (SV-522) de
/// `clip`, dits seulement s'ils y sont.
fn added(fields: &mut Map<String, Value>, clip: &Clip) {
    if !clip.extension_effects.is_empty() {
        let effects = json!(clip.extension_effects);
        fields.insert("extension_effects".to_owned(), effects);
    }
    if !clip.stabilization.is_off() {
        fields.insert("stabilization".to_owned(), json!(clip.stabilization));
    }
}

/// La transformation entière, chaque membre comme au fichier — un entier,
/// ou ses images clés (SV-422) —, l'instant de chaque image clé écrit deux
/// fois, `at` et `at_display` (ADR 0007).
fn transform(transform: &Transform) -> Value {
    let mut value = json!(transform);
    displayed(&mut value, "x", &transform.x);
    displayed(&mut value, "y", &transform.y);
    displayed(&mut value, "scale", &transform.scale);
    displayed(&mut value, "rotation", &transform.rotation);
    displayed(&mut value, "opacity", &transform.opacity);
    displayed(&mut value, "crop_top", &transform.crop_top);
    displayed(&mut value, "crop_bottom", &transform.crop_bottom);
    displayed(&mut value, "crop_left", &transform.crop_left);
    displayed(&mut value, "crop_right", &transform.crop_right);
    value
}

/// Les effets du son (SV-414) et de l'image (SV-446) dans un objet,
/// comme `set_clip { effects }` les reçoit : chaque membre comme au
/// fichier, les membres neutres tus, chaque image clé doublée de son
/// `at_display`.
fn effects(clip: &Clip, picture: &VideoEffects) -> Value {
    let mut value = if clip.effects.is_neutral() {
        json!({})
    } else {
        json!(clip.effects)
    };
    if let (Value::Object(all), Value::Object(drawn)) = (&mut value, json!(picture)) {
        all.extend(drawn);
    }
    let names = ["blur", "sharpen", "vignette", "grain", "monochrome"];
    for (name, amount) in names.into_iter().zip(picture.amounts()) {
        displayed(&mut value, name, amount);
    }
    if let Some(lut) = &picture.lut {
        displayed(&mut value, "lut/strength", &lut.strength);
    }
    value
}

/// Le masque comme au fichier, chaque image clé doublée de son
/// `at_display`.
fn cutout(mask: &Mask) -> Value {
    let mut value = json!(mask);
    let names = ["x", "y", "width", "height", "feather"];
    for (name, share) in names.into_iter().zip(mask.shares()) {
        displayed(&mut value, name, share);
    }
    value
}

/// Les mouvements de caméra (SV-431) comme au fichier, chaque instant et
/// chaque durée doublés de leur affichage (ADR 0007).
fn motion(motion: &Motion) -> Value {
    let mut value = json!(motion);
    let mut shown = |pointer: String, name: &str, at: Timecode| {
        if let Some(Value::Object(written)) = value.pointer_mut(&pointer) {
            written.insert(format!("{name}_display"), json!(at.to_string()));
        }
    };
    for (rank, punch) in motion.punch.iter().enumerate() {
        shown(format!("/punch/{rank}"), "at", punch.at);
    }
    for (rank, shake) in motion.shake.iter().enumerate() {
        shown(format!("/shake/{rank}"), "at", shake.at);
        shown(format!("/shake/{rank}"), "duration", shake.duration);
    }
    if let (Some(pulse), Some(Value::Object(written))) =
        (&motion.pulse, value.pointer_mut("/pulse"))
    {
        let shown: Vec<String> = pulse.at.iter().map(ToString::to_string).collect();
        written.insert("at_display".to_owned(), json!(shown));
    }
    value
}

/// Ajoute `at_display` à chaque image clé du membre `name` de `value`.
fn displayed<const MIN: i32, const MAX: i32>(
    value: &mut Value,
    name: &str,
    animated: &Animated<MIN, MAX>,
) {
    for (rank, key) in animated.keys().iter().enumerate() {
        if let Some(Value::Object(written)) = value.pointer_mut(&format!("/{name}/keys/{rank}")) {
            written.insert("at_display".to_owned(), json!(key.at.to_string()));
        }
    }
}

/// Un calque texte : son identifiant, sa piste, l'intervalle où il est
/// visible, le texte affiché, puis son style, son ancre et sa position
/// dans les mots de `text_layer_edit` (SV-423).
pub(super) fn layer(track: TrackId, layer: &TextLayer) -> Value {
    let mut fields = Map::new();
    fields.insert("id".to_owned(), text(layer.id));
    fields.insert("track_id".to_owned(), text(track));
    fields.insert("range".to_owned(), time::interval(layer.range));
    fields.insert("content".to_owned(), json!(layer.content()));
    for (name, value) in placed_style(layer) {
        fields.insert(name.to_owned(), value);
    }
    Value::Object(fields)
}

/// Une transition : la coupe qui la nomme — elle n'a pas d'identifiant —,
/// sa forme et sa durée.
pub(super) fn transition(track: TrackId, at: Timecode, transition: &Transition) -> Value {
    let mut fields = Map::new();
    fields.insert("track_id".to_owned(), text(track));
    time::write(&mut fields, "at", at);
    fields.insert("kind".to_owned(), json!(fade(transition.kind)));
    time::write(&mut fields, "duration", transition.duration);
    Value::Object(fields)
}

/// Un marqueur : l'instant qu'il nomme, son libellé, sa catégorie et la
/// note de qui l'a posé.
pub(super) fn marker(marker: &Marker) -> Value {
    let mut fields = Map::new();
    fields.insert("id".to_owned(), text(marker.id));
    time::write(&mut fields, "at", marker.at);
    fields.insert("label".to_owned(), json!(marker.label));
    fields.insert("color".to_owned(), json!(color(marker.color)));
    fields.insert("note".to_owned(), json!(marker.note));
    Value::Object(fields)
}

/// La nature d'une piste, en `snake_case`.
pub(super) fn kind(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Video => "video",
        TrackKind::Audio => "audio",
        TrackKind::Subtitle => "subtitle",
        TrackKind::Text => "text",
    }
}

/// La forme d'une transition, en `snake_case`.
const fn fade(kind: TransitionKind) -> &'static str {
    match kind {
        TransitionKind::CrossFade => "cross_fade",
        TransitionKind::DipToBlack => "dip_to_black",
        TransitionKind::DipToWhite => "dip_to_white",
        TransitionKind::WipeFromLeft => "wipe_from_left",
        TransitionKind::WipeFromRight => "wipe_from_right",
        TransitionKind::WipeFromTop => "wipe_from_top",
        TransitionKind::WipeFromBottom => "wipe_from_bottom",
        TransitionKind::SlideFromLeft => "slide_from_left",
        TransitionKind::SlideFromRight => "slide_from_right",
        TransitionKind::SlideFromTop => "slide_from_top",
        TransitionKind::SlideFromBottom => "slide_from_bottom",
        TransitionKind::PushFromLeft => "push_from_left",
        TransitionKind::PushFromRight => "push_from_right",
        TransitionKind::PushFromTop => "push_from_top",
        TransitionKind::PushFromBottom => "push_from_bottom",
        TransitionKind::ZoomIn => "zoom_in",
        TransitionKind::CircleOpen => "circle_open",
        TransitionKind::CircleClose => "circle_close",
        TransitionKind::Dissolve => "dissolve",
        TransitionKind::Blur => "blur",
        TransitionKind::Pixelize => "pixelize",
        TransitionKind::CurtainHorizontal => "curtain_horizontal",
        TransitionKind::CurtainVertical => "curtain_vertical",
    }
}

/// La catégorie d'un marqueur, en `snake_case`.
fn color(color: MarkerColor) -> &'static str {
    match color {
        MarkerColor::Red => "red",
        MarkerColor::Orange => "orange",
        MarkerColor::Yellow => "yellow",
        MarkerColor::Green => "green",
        MarkerColor::Cyan => "cyan",
        MarkerColor::Blue => "blue",
        MarkerColor::Purple => "purple",
        MarkerColor::White => "white",
    }
}
