//! L'habillage d'un calque texte tel que `timeline_inspect` le rend
//! (SV-423) : ce que la carte « Style du texte » de l'inspecteur montre et règle.
//!
//! **Un serveur d'avant SV-423** ne rend ni style, ni ancre, ni position :
//! le calque n'a alors pas d'habillage lu ([`Block::title`] à `None`), et la
//! carte part des valeurs neutres.
//!
//! [`Block::title`]: super::Block::title

use serde::Deserialize;
use svarog_timeline::{Anchor, Animation, Placement, Ratio, TextLayer, TextMotion, TimeRange};

use super::ItemId;

mod whole;

/// Les réglages glissés d'un titre, en pixels de l'image rendue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Knobs {
    /// Le corps.
    pub size: u16,
    /// Le décalage de l'ombre vers la droite ; `0` et `0` : pas d'ombre.
    pub shadow_x: i16,
    /// Le décalage de l'ombre vers le bas.
    pub shadow_y: i16,
    /// L'espace ajouté entre deux lignes.
    pub line_spacing: u16,
    /// La marge du fond autour du texte.
    pub box_padding: u16,
}

impl Knobs {
    /// Ceux d'un titre que la fenêtre pose : 64 pixels, rien d'autre.
    pub const NEUTRAL: Self = Self {
        size: 64,
        shadow_x: 0,
        shadow_y: 0,
        line_spacing: 0,
        box_padding: 0,
    };
}

/// L'habillage d'un calque : ses réglages, son gras, la couleur de son
/// ombre et le placement prêt qu'il occupe, s'il en occupe un.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title {
    /// Les réglages glissés.
    pub knobs: Knobs,
    /// Vrai si ses glyphes sont gras.
    pub bold: bool,
    /// La couleur de son ombre, `"#rrggbbaa"`, s'il en porte une.
    pub shadow_color: Option<String>,
    /// Le placement prêt dont il porte l'ancre et la position.
    pub placement: Option<Placement>,
    /// Le point du bloc posé sur `position` (SV-426).
    pub anchor: Anchor,
    /// Où son ancre tombe, en fractions de la largeur et de la hauteur.
    pub position: (Ratio, Ratio),
    /// Son entrée et sa sortie animées (SV-427).
    pub motion: TextMotion,
    /// Le calque entier, tel que la ressource du projet le porte : ce que
    /// le moniteur dessine pendant la lecture (SV-470) ; `None` lu par
    /// pages, qui n'en rendent qu'une part.
    pub layer: Option<Box<TextLayer>>,
}

/// Le style, l'ancre et la position d'un calque, sous leurs noms du fil.
#[derive(Deserialize)]
pub(super) struct TitleWire {
    style: StyleWire,
    anchor: AnchorWire,
    position: PositionWire,
    // Un serveur d'avant SV-427 ne les rend pas : immobile.
    #[serde(default)]
    entrance: Option<Animation>,
    #[serde(default)]
    exit: Option<Animation>,
}

#[derive(Deserialize)]
struct StyleWire {
    size_px: u16,
    bold: bool,
    shadow: Option<ShadowWire>,
    line_spacing_px: u16,
    box_padding_px: u16,
    /// Le reste du style, que le moniteur dessine (SV-470) ; un serveur
    /// qui en tait une part laisse le calque entier à `None`.
    #[serde(flatten)]
    rest: whole::RestWire,
}

#[derive(Deserialize)]
struct ShadowWire {
    color: String,
    offset_x_px: i16,
    offset_y_px: i16,
    // Un serveur d'avant SV-470 ne le rend pas : une ombre nette.
    #[serde(default)]
    blur_px: u16,
}

#[derive(Deserialize)]
struct PositionWire {
    x: Ratio,
    y: Ratio,
}

/// Les neuf ancres, en `snake_case` comme l'outil les écrit.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum AnchorWire {
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    Center,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl From<TitleWire> for Title {
    fn from(wire: TitleWire) -> Self {
        let style = wire.style;
        let offsets = style
            .shadow
            .as_ref()
            .map_or((0, 0), |shadow| (shadow.offset_x_px, shadow.offset_y_px));
        let position = (wire.position.x, wire.position.y);
        Self {
            knobs: Knobs {
                size: style.size_px,
                shadow_x: offsets.0,
                shadow_y: offsets.1,
                line_spacing: style.line_spacing_px,
                box_padding: style.box_padding_px,
            },
            bold: style.bold,
            shadow_color: style.shadow.map(|shadow| shadow.color),
            placement: Placement::of(anchor(wire.anchor), position),
            anchor: anchor(wire.anchor),
            position,
            motion: TextMotion {
                entrance: wire.entrance,
                exit: wire.exit,
            },
            layer: None,
        }
    }
}

impl Title {
    /// L'habillage lu de `wire`, avec le calque entier qu'il décrit, si le
    /// serveur en rend tout le style (SV-470).
    pub(super) fn read(wire: TitleWire, id: &ItemId, span: TimeRange, content: &str) -> Self {
        let layer = whole::layer(&wire, id, span, content).map(Box::new);
        Self {
            layer,
            ..Self::from(wire)
        }
    }
}

const fn anchor(wire: AnchorWire) -> Anchor {
    match wire {
        AnchorWire::TopLeft => Anchor::TopLeft,
        AnchorWire::TopCenter => Anchor::TopCenter,
        AnchorWire::TopRight => Anchor::TopRight,
        AnchorWire::CenterLeft => Anchor::CenterLeft,
        AnchorWire::Center => Anchor::Center,
        AnchorWire::CenterRight => Anchor::CenterRight,
        AnchorWire::BottomLeft => Anchor::BottomLeft,
        AnchorWire::BottomCenter => Anchor::BottomCenter,
        AnchorWire::BottomRight => Anchor::BottomRight,
    }
}

impl Title {
    /// L'habillage de `layer`, lu du domaine même : celui d'une scène
    /// montée sans serveur (`current.rs`).
    pub(super) fn of(layer: &TextLayer) -> Self {
        let finish = layer.style.finish;
        let offsets = finish
            .shadow
            .map_or((0, 0), |shadow| (shadow.offset_x_px, shadow.offset_y_px));
        Self {
            knobs: Knobs {
                size: layer.style.size_px,
                shadow_x: offsets.0,
                shadow_y: offsets.1,
                line_spacing: finish.line_spacing_px,
                box_padding: finish.box_padding_px,
            },
            bold: finish.bold,
            shadow_color: finish.shadow.map(|shadow| shadow.color.to_string()),
            placement: Placement::of(layer.anchor, layer.position()),
            anchor: layer.anchor,
            position: layer.position(),
            motion: layer.motion,
            layer: Some(Box::new(layer.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::page::LayerEntry;
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn layer() -> serde_json::Value {
        json!({
            "id": "4", "track_id": "2", "content": "Fin",
            "range": { "start": "0/1", "duration": "1/1" },
        })
    }

    #[test]
    fn a_layer_of_a_server_before_sv_423_has_no_title() -> TestResult {
        let entry: LayerEntry = serde_json::from_value(layer())?;
        assert_eq!(entry.block.title, None);
        Ok(())
    }

    #[test]
    fn a_dressed_layer_reads_its_knobs_its_shadow_and_its_placement() -> TestResult {
        let mut wire = layer();
        wire["style"] = json!({
            "font_family": "Arial", "size_px": 80, "color": "#ffffffff",
            "outline": null, "background": null, "align": "center", "bold": true,
            "shadow": { "color": "#000000cc", "offset_x_px": -3, "offset_y_px": 4 },
            "line_spacing_px": 6, "box_padding_px": 12,
        });
        wire["anchor"] = json!("bottom_center");
        wire["position"] = json!({ "x": "1/2", "y": "9/10" });
        let entry: LayerEntry = serde_json::from_value(wire)?;
        let expected = Title {
            knobs: Knobs {
                size: 80,
                shadow_x: -3,
                shadow_y: 4,
                line_spacing: 6,
                box_padding: 12,
            },
            bold: true,
            shadow_color: Some("#000000cc".to_owned()),
            placement: Some(Placement::Bottom),
            anchor: Anchor::BottomCenter,
            position: (Ratio::new(1, 2)?, Ratio::new(9, 10)?),
            motion: TextMotion::default(),
            layer: None,
        };
        let title = entry.block.title.ok_or("pas d'habillage")?;
        assert_eq!(
            Title {
                layer: None,
                ..title
            },
            expected
        );
        Ok(())
    }

    #[test]
    fn a_moving_layer_reads_its_entrance_and_a_still_one_none() -> TestResult {
        let mut wire = layer();
        wire["style"] = json!({
            "font_family": "Arial", "size_px": 80, "color": "#ffffffff",
            "outline": null, "background": null, "align": "center", "bold": false,
            "shadow": null, "line_spacing_px": 0, "box_padding_px": 0,
        });
        wire["anchor"] = json!("center");
        wire["position"] = json!({ "x": "1/2", "y": "1/2" });
        let still: LayerEntry = serde_json::from_value(wire.clone())?;
        let still = still.block.title.ok_or("pas d'habillage")?;
        assert!(still.motion.is_still());
        wire["entrance"] = json!({ "kind": "pop", "duration": "3/25" });
        wire["exit"] = json!(null);
        let moving: LayerEntry = serde_json::from_value(wire)?;
        let moving = moving.block.title.ok_or("pas d'habillage")?;
        let pop = svarog_timeline::AnimationKind::Pop;
        assert_eq!(moving.motion.entrance.map(|it| it.kind), Some(pop));
        assert_eq!(moving.motion.exit, None);
        Ok(())
    }
}
