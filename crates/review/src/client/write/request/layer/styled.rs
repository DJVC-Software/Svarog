//! Un préréglage écrit par un fournisseur (SV-473), dans la forme de
//! `text_layer_edit { op: "update" }` : chaque champ du style nommé,
//! `"none"` pour ce qu'il n'a pas, l'entrée et la sortie avec lui.

use rmcp::model::JsonObject;
use serde_json::{Value, json};
use svarog_timeline::Animation;

use crate::domain::Styling;

/// Le mot qui retire un contour, un fond ou une ombre.
const NONE: &str = "none";

/// Les champs de l'`update` qui pose `styling` ; `moved` écrit un geste.
pub(in crate::client::write::request) fn fields(
    styling: &Styling,
    moved: fn(Option<Animation>) -> Value,
) -> JsonObject {
    let mut style = json!({
        "size_px": styling.size_px,
        "color": styling.color.to_string(),
        "bold": styling.bold,
        "outline": styling.outline.map_or_else(|| json!(NONE), |stroke| json!({
            "color": stroke.color.to_string(),
            "width_px": stroke.width_px,
        })),
        "shadow": styling.shadow.map_or_else(|| json!(NONE), |cast| json!({
            "color": cast.color.to_string(),
            "offset_x_px": cast.offset_x_px,
            "offset_y_px": cast.offset_y_px,
            "blur_px": cast.blur_px,
        })),
        "background": styling.plate.map_or_else(|| NONE.to_owned(), |plate| plate.color.to_string()),
        "box_padding_px": styling.plate.map_or(0, |plate| plate.padding_px),
        "box_radius_px": styling.plate.map_or(0, |plate| plate.radius_px),
        "box_outline": NONE,
    });
    if let Some(family) = &styling.font_family {
        style["font_family"] = json!(family);
    }
    let mut written = JsonObject::new();
    written.insert("style".to_owned(), style);
    written.insert("entrance".to_owned(), moved(styling.motion.entrance));
    written.insert("exit".to_owned(), moved(styling.motion.exit));
    written
}

#[cfg(test)]
mod tests {
    use svarog_timeline::{Animation, AnimationKind, Rgba, Timecode};

    use super::super::super::edit;
    use crate::domain::{ItemId, LayerChange, LayerOp, Op, Stroke, Styling};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn neon() -> Result<Styling, Box<dyn std::error::Error>> {
        let pop = Animation::new(AnimationKind::Pop, Timecode::new(120, 1000)?)?;
        Ok(Styling {
            name: "Néon".into(),
            font_family: None,
            size_px: 96,
            color: "#ffffffff".parse::<Rgba>()?,
            bold: true,
            outline: Some(Stroke {
                color: "#00e5ffff".parse()?,
                width_px: 6,
            }),
            shadow: None,
            plate: None,
            motion: svarog_timeline::TextMotion {
                entrance: Some(pop),
                exit: None,
            },
        })
    }

    fn update(id: &str, styling: &Styling) -> Op {
        Op::Layer(LayerOp::Update {
            layer: ItemId(id.into()),
            change: LayerChange::Styling(Box::new(styling.clone())),
        })
    }

    /// LE CRITÈRE : un préréglage sur deux titres part en un seul lot de
    /// `text_layer_edit`, chaque champ nommé, `"none"` pour ce qu'il n'a
    /// pas, la police du titre gardée.
    #[test]
    fn a_preset_on_two_titles_leaves_as_one_text_layer_batch_written_whole() -> TestResult {
        let styling = neon()?;
        let call = edit(&Op::Batch(vec![
            update("12", &styling),
            update("14", &styling),
        ]));
        assert_eq!(call.name, "text_layer_edit");
        let arguments = call.arguments.ok_or("aucun argument")?;
        assert_eq!(arguments["op"], "batch");
        let first = &arguments["ops"][0];
        assert_eq!(
            (first["op"].as_str(), first["layer_id"].as_str()),
            (Some("update"), Some("12"))
        );
        let style = &first["style"];
        assert_eq!(style["outline"]["color"], "#00e5ffff");
        assert_eq!(
            (style["background"].as_str(), style["shadow"].as_str()),
            (Some("none"), Some("none"))
        );
        assert!(style.get("font_family").is_none());
        assert_eq!(first["entrance"]["kind"], "pop");
        assert_eq!(first["entrance"]["duration"], "3/25");
        assert_eq!(first["exit"]["kind"], "none");
        Ok(())
    }
}
