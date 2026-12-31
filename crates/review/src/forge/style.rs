//! Le style de titre qu'un fournisseur écrit (SV-473) : un JSON strict,
//! demandé par la sortie structurée du service ([`schema`]), puis relu
//! ici et jugé dans les limites de ce que le rendu d'un calque sait faire
//! ([`parse`]). Ce qui en sort est refusé en clair, jamais rogné : un
//! préréglage qui ne serait pas celui qu'on a lu tromperait.
//!
//! **Les bornes sont celles de la fenêtre et du rendu** : le corps de 8 à
//! 400 pixels comme l'inspecteur (`inspector/text/finish.rs`), les
//! décalages d'ombre de −50 à 50, la marge du fond jusqu'à 200, la durée
//! d'un geste de 1/10 à 2 s comme `TextMotion`. **Un fond exclut contour
//! et ombre**, la règle des modèles de SV-478.

use serde::Deserialize;
use serde_json::{Value, json};
use svarog_timeline::{Animation, AnimationKind, Rgba, TextMotion, Timecode};

use crate::domain::{Cast, Plate, Stroke, Styling};

/// Les consignes qui accompagnent une demande de style.
pub(crate) const RULES: &str = "Tu proposes le style d'un titre de vidéo courte. Rends un seul \
    objet JSON conforme au schéma, rien d'autre. Limites du rendu : corps de 8 à 400 px ; \
    couleurs en #rrggbbaa ; contour de 1 à 40 px ; ombre décalée de -50 à 50 px, flou de 0 à \
    50 ; fond avec marge et rayon de 0 à 200 px, et un fond exclut contour et ombre (null) ; \
    entrée et sortie parmi fade, slide_up, slide_down, slide_left, slide_right, zoom, pop, \
    bounce, typewriter, de 100 à 2000 ms ; font_family null pour garder la police du titre.";

/// Les gestes, tels que le schéma les nomme.
const KINDS: [&str; 9] = [
    "fade",
    "slide_up",
    "slide_down",
    "slide_left",
    "slide_right",
    "zoom",
    "pop",
    "bounce",
    "typewriter",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    name: String,
    font_family: Option<String>,
    size_px: i64,
    color: Rgba,
    bold: bool,
    outline: Option<RawStroke>,
    shadow: Option<RawCast>,
    background: Option<RawPlate>,
    entrance: Option<RawMove>,
    exit: Option<RawMove>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStroke {
    color: Rgba,
    width_px: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCast {
    color: Rgba,
    offset_x_px: i64,
    offset_y_px: i64,
    blur_px: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlate {
    color: Rgba,
    padding_px: i64,
    radius_px: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMove {
    kind: AnimationKind,
    duration_ms: i64,
}

/// Le schéma JSON strict d'un style : chaque objet fermé, chaque champ
/// requis, `null` pour ce qui manque.
pub(crate) fn schema() -> Value {
    let color = json!({ "type": "string", "pattern": "^#[0-9a-fA-F]{8}$" });
    let int = json!({ "type": "integer" });
    let closed = |properties: Value| {
        let required: Vec<String> = properties
            .as_object()
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default();
        json!({ "type": "object", "properties": properties,
                "required": required, "additionalProperties": false })
    };
    let nullable = |object: Value| json!({ "anyOf": [object, { "type": "null" }] });
    let moved = nullable(closed(json!({
        "kind": { "type": "string", "enum": KINDS }, "duration_ms": int })));
    closed(json!({
        "name": { "type": "string" },
        "font_family": { "type": ["string", "null"] },
        "size_px": int, "color": color, "bold": { "type": "boolean" },
        "outline": nullable(closed(json!({ "color": color, "width_px": int }))),
        "shadow": nullable(closed(json!({ "color": color, "offset_x_px": int,
            "offset_y_px": int, "blur_px": int }))),
        "background": nullable(closed(json!({ "color": color, "padding_px": int,
            "radius_px": int }))),
        "entrance": moved, "exit": moved,
    }))
}

/// Le préréglage que `text` décrit, ou pourquoi il est refusé.
pub(crate) fn parse(text: &str) -> Result<Styling, String> {
    let raw: Raw = serde_json::from_str(text.trim())
        .map_err(|error| format!("le fournisseur n'a pas rendu un style lisible : {error}"))?;
    let name = named(&raw.name, "nom", 40)?;
    let font_family = raw
        .font_family
        .as_deref()
        .map(|family| named(family, "police", 64))
        .transpose()?;
    if raw.color.a == 0 {
        return Err("hors des limites du rendu : texte transparent".into());
    }
    if raw.background.is_some() && (raw.outline.is_some() || raw.shadow.is_some()) {
        return Err("hors des limites du rendu : un fond exclut contour et ombre".into());
    }
    Ok(Styling {
        name,
        font_family,
        size_px: within(raw.size_px, "corps", (8, 400))?,
        color: raw.color,
        bold: raw.bold,
        outline: raw.outline.as_ref().map(stroke).transpose()?,
        shadow: raw.shadow.as_ref().map(cast).transpose()?,
        plate: raw.background.as_ref().map(plate).transpose()?,
        motion: TextMotion {
            entrance: raw.entrance.as_ref().map(moved).transpose()?,
            exit: raw.exit.as_ref().map(moved).transpose()?,
        },
    })
}

fn stroke(raw: &RawStroke) -> Result<Stroke, String> {
    Ok(Stroke {
        color: raw.color,
        width_px: within(raw.width_px, "contour", (1, 40))?,
    })
}

fn cast(raw: &RawCast) -> Result<Cast, String> {
    Ok(Cast {
        color: raw.color,
        offset_x_px: within(raw.offset_x_px, "ombre", (-50, 50))?,
        offset_y_px: within(raw.offset_y_px, "ombre", (-50, 50))?,
        blur_px: within(raw.blur_px, "flou", (0, 50))?,
    })
}

fn plate(raw: &RawPlate) -> Result<Plate, String> {
    Ok(Plate {
        color: raw.color,
        padding_px: within(raw.padding_px, "marge du fond", (0, 200))?,
        radius_px: within(raw.radius_px, "rayon du fond", (0, 200))?,
    })
}

fn moved(raw: &RawMove) -> Result<Animation, String> {
    let millis = within::<i64>(raw.duration_ms, "durée d'un geste", (100, 2000))?;
    let duration = Timecode::new(millis, 1000).map_err(|error| error.to_string())?;
    Animation::new(raw.kind, duration).map_err(|error| error.to_string())
}

/// `value`, s'il tient dans `(least, most)` et dans `T`.
fn within<T: TryFrom<i64>>(value: i64, what: &str, (least, most): (i64, i64)) -> Result<T, String> {
    let refused = || format!("hors des limites du rendu : {what} {value} ({least} à {most})");
    if !(least..=most).contains(&value) {
        return Err(refused());
    }
    T::try_from(value).map_err(|_| refused())
}

/// `text` sans blanc autour, non vide, sous `most` caractères, sans
/// caractère de commande ni ce qu'un filtre de rendu lirait comme une
/// syntaxe.
fn named(text: &str, what: &str, most: usize) -> Result<String, String> {
    let text = text.trim();
    let odd = |c: char| c.is_control() || matches!(c, ':' | '\'' | '\\' | '"' | '=' | ',');
    if text.is_empty() || text.chars().count() > most || text.chars().any(odd) {
        return Err(format!("{what} refusé : « {text} »"));
    }
    Ok(text.to_owned())
}

/// `styling` dans la forme du schéma, telle qu'un fournisseur l'écrit.
pub(crate) fn shape(styling: &Styling) -> Value {
    let moved = |animation: Option<Animation>| {
        animation.map(|animation| {
            let duration = animation.duration();
            let millis = duration.num() * 1000 / i64::from(duration.den().get());
            json!({ "kind": animation.kind, "duration_ms": millis })
        })
    };
    json!({
        "name": styling.name,
        "font_family": styling.font_family,
        "size_px": styling.size_px,
        "color": styling.color,
        "bold": styling.bold,
        "outline": styling.outline.map(|it| json!({ "color": it.color, "width_px": it.width_px })),
        "shadow": styling.shadow.map(|it| json!({ "color": it.color,
            "offset_x_px": it.offset_x_px, "offset_y_px": it.offset_y_px, "blur_px": it.blur_px })),
        "background": styling.plate.map(|it| json!({ "color": it.color,
            "padding_px": it.padding_px, "radius_px": it.radius_px })),
        "entrance": moved(styling.motion.entrance),
        "exit": moved(styling.motion.exit),
    })
}

/// `styling` jugé de nouveau dans les limites du rendu.
pub(crate) fn recheck(styling: &Styling) -> Result<(), String> {
    parse(&shape(styling).to_string()).map(|_| ())
}

#[cfg(test)]
mod tests;
