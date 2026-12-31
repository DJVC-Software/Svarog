//! L'apparence d'un calque à la frontière : entière pour `create`, champ
//! par champ pour `update`.
//!
//! **Retirer un contour, un fond ou une ombre s'écrit `"none"`.** L'ADR
//! 0007 veut que l'absence d'un paramètre facultatif et `null` valent la
//! même chose ; en `update`, les deux disent donc « ne change pas », et il
//! faut une troisième écriture pour « plus rien ». `"none"` est un mot,
//! qu'aucune couleur `#rrggbbaa` ni aucun objet ne peut être : il ne se
//! confond avec aucune valeur, et `create` le lit de même, pour qu'un agent
//! n'ait qu'une grammaire à apprendre pour les deux opérations.
//!
//! **Un modèle passe avant les champs nommés** (SV-423) : `create` pose la
//! police, le corps et l'alignement, puis le modèle, puis les champs
//! facultatifs nommés, qui gagnent donc toujours (`changes.rs`).

use rmcp::schemars;
use serde::Deserialize;
use serde_json::json;
use svarog_timeline::{Align, Finish, Rgba, TextPreset, TextStyle};

use crate::error::ToolError;

use super::changes::{Change, StyleChanges};
use super::outline::OutlineParam;
use super::shadow::ShadowParam;

/// Le mot qui retire un fond, écrit à la place d'une couleur.
const NONE: &str = "none";

/// La couleur des glyphes d'un calque neuf qui n'en nomme pas.
const WHITE: Rgba = Rgba {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

/// Apparence d'un calque neuf.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::text_layer) struct StyleParams {
    /// Famille de police telle que le système la nomme : `"DejaVu Sans"`,
    /// `"Arial"`. Une famille absente du poste ne fait pas refuser cet
    /// appel : elle fait échouer le rendu en `font_not_found`, que
    /// `render_status` rapporte.
    font_family: String,
    /// Corps du texte, en pixels de l'image rendue : `48`.
    size_px: u16,
    /// Couleur des glyphes, `"#rrggbbaa"` : rouge, vert, bleu et opacité,
    /// deux chiffres hexadécimaux chacun ; celle du modèle, sinon
    /// `"#ffffffff"`, un blanc opaque, par défaut.
    #[serde(default)]
    color: Option<String>,
    /// Contour des glyphes, `{ "color": "#000000ff", "width_px": 2 }`, ou
    /// `"none"` ; celui du modèle, sinon aucun, par défaut.
    #[serde(default)]
    outline: Option<OutlineParam>,
    /// Fond du bloc de texte, `"#rrggbbaa"`, ou `"none"` ; celui du modèle,
    /// sinon aucun, par défaut.
    #[serde(default)]
    background: Option<String>,
    /// Alignement des lignes d'un texte de plusieurs lignes dans son bloc.
    align: AlignParams,
    /// Glyphes gras ; ceux du modèle, sinon maigres, par défaut.
    #[serde(default)]
    bold: Option<bool>,
    /// Ombre portée, `{ "color": "#000000cc", "offset_x_px": 4,
    /// "offset_y_px": 4 }`, ou `"none"` ; celle du modèle, sinon aucune,
    /// par défaut.
    #[serde(default)]
    shadow: Option<ShadowParam>,
    /// Espace ajouté entre deux lignes, en pixels de l'image rendue ; `0`
    /// par défaut.
    #[serde(default)]
    line_spacing_px: Option<u16>,
    /// Marge du fond autour du texte, en pixels de l'image rendue ; celle
    /// du modèle, sinon `0`, par défaut. Sans fond, elle ne dessine rien.
    #[serde(default)]
    box_padding_px: Option<u16>,
    /// Rayon des coins du fond, en pixels de l'image rendue ; `0`, des
    /// coins droits, par défaut.
    #[serde(default)]
    box_radius_px: Option<u16>,
    /// Contour du fond, tracé à son bord intérieur, `{ "color", "width_px" }`,
    /// ou `"none"` ; aucun par défaut.
    #[serde(default)]
    box_outline: Option<OutlineParam>,
}

/// Les champs du style à changer ; chacun absent, ou `null`, garde sa
/// valeur.
// `Default` : un `update` sans `style` est un style où rien ne change.
#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::text_layer) struct StylePatch {
    /// Famille de police neuve, telle que le système la nomme ; celle en
    /// place par défaut.
    #[serde(default)]
    font_family: Option<String>,
    /// Corps neuf, en pixels de l'image rendue ; celui en place par défaut.
    #[serde(default)]
    size_px: Option<u16>,
    /// Couleur neuve des glyphes, `"#rrggbbaa"` ; celle en place par
    /// défaut.
    #[serde(default)]
    color: Option<String>,
    /// Contour neuf, `{ "color", "width_px" }` entier, ou `"none"` pour
    /// retirer le contour ; celui en place par défaut, `null` compris.
    #[serde(default)]
    outline: Option<OutlineParam>,
    /// Fond neuf, `"#rrggbbaa"`, ou `"none"` pour retirer le fond ; celui
    /// en place par défaut, `null` compris.
    #[serde(default)]
    background: Option<String>,
    /// Alignement neuf des lignes ; celui en place par défaut.
    #[serde(default)]
    align: Option<AlignParams>,
    /// Gras ou maigre ; celui en place par défaut.
    #[serde(default)]
    bold: Option<bool>,
    /// Ombre neuve, `{ "color", "offset_x_px", "offset_y_px" }` entière, ou
    /// `"none"` pour la retirer ; celle en place par défaut, `null` compris.
    #[serde(default)]
    shadow: Option<ShadowParam>,
    /// Interligne neuf, en pixels ; celui en place par défaut.
    #[serde(default)]
    line_spacing_px: Option<u16>,
    /// Marge neuve du fond, en pixels ; celle en place par défaut.
    #[serde(default)]
    box_padding_px: Option<u16>,
    /// Rayon neuf des coins du fond, en pixels ; celui en place par défaut.
    #[serde(default)]
    box_radius_px: Option<u16>,
    /// Contour neuf du fond, `{ "color", "width_px" }` entier, ou `"none"`
    /// pour le retirer ; celui en place par défaut, `null` compris.
    #[serde(default)]
    box_outline: Option<OutlineParam>,
}

/// Alignement des lignes d'un texte de plusieurs lignes dans son bloc.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools::text_layer) enum AlignParams {
    /// Lignes alignées à gauche.
    Left,
    /// Lignes centrées.
    Center,
    /// Lignes alignées à droite.
    Right,
}

/// Les champs qui peuvent manquer, tels que l'une ou l'autre forme les a
/// lus.
struct Optional {
    color: Option<String>,
    outline: Option<OutlineParam>,
    background: Option<String>,
    bold: Option<bool>,
    shadow: Option<ShadowParam>,
    line_spacing_px: Option<u16>,
    box_padding_px: Option<u16>,
    box_radius_px: Option<u16>,
    box_outline: Option<OutlineParam>,
}

impl StyleParams {
    /// Le style du domaine : la police, le corps et l'alignement, puis
    /// `preset`, puis les champs nommés.
    ///
    /// # Errors
    ///
    /// `invalid_color` sur une couleur, avec le nom du paramètre fautif.
    pub(super) fn style(self, preset: Option<TextPreset>) -> Result<TextStyle, ToolError> {
        let base = TextStyle {
            font_family: self.font_family,
            size_px: self.size_px,
            color: WHITE,
            outline: None,
            background: None,
            align: self.align.align(),
            finish: Finish::default(),
        };
        let mut style = preset.map_or_else(|| base.clone(), |preset| preset.apply(&base));
        let optional = Optional {
            color: self.color,
            outline: self.outline,
            background: self.background,
            bold: self.bold,
            shadow: self.shadow,
            line_spacing_px: self.line_spacing_px,
            box_padding_px: self.box_padding_px,
            box_radius_px: self.box_radius_px,
            box_outline: self.box_outline,
        };
        optional.changes(None, None, None)?.apply(&mut style);
        Ok(style)
    }
}

impl StylePatch {
    /// Les changements, leurs couleurs lues.
    ///
    /// # Errors
    ///
    /// `invalid_color` sur une couleur, avec le nom du paramètre fautif.
    pub(super) fn changes(self) -> Result<StyleChanges, ToolError> {
        let optional = Optional {
            color: self.color,
            outline: self.outline,
            background: self.background,
            bold: self.bold,
            shadow: self.shadow,
            line_spacing_px: self.line_spacing_px,
            box_padding_px: self.box_padding_px,
            box_radius_px: self.box_radius_px,
            box_outline: self.box_outline,
        };
        let align = self.align.map(AlignParams::align);
        optional.changes(self.font_family, self.size_px, align)
    }
}

impl Optional {
    /// Les changements que ces champs demandent, avec la police, le corps
    /// et l'alignement donnés.
    fn changes(
        self,
        font_family: Option<String>,
        size_px: Option<u16>,
        align: Option<Align>,
    ) -> Result<StyleChanges, ToolError> {
        Ok(StyleChanges {
            font_family,
            size_px,
            color: self
                .color
                .map(|text| color(&text, "style.color"))
                .transpose()?,
            outline: match self.outline {
                Some(asked) => Change::of(asked.outline()?),
                None => Change::Keep,
            },
            background: match self.background.as_deref() {
                Some(asked) => Change::of(background(asked)?),
                None => Change::Keep,
            },
            align,
            bold: self.bold,
            shadow: match self.shadow {
                Some(asked) => Change::of(asked.shadow()?),
                None => Change::Keep,
            },
            line_spacing_px: self.line_spacing_px,
            box_padding_px: self.box_padding_px,
            box_radius_px: self.box_radius_px,
            box_outline: match self.box_outline {
                Some(asked) => Change::of(asked.named("style.box_outline.color")?),
                None => Change::Keep,
            },
        })
    }
}

impl AlignParams {
    /// L'alignement du domaine.
    const fn align(self) -> Align {
        match self {
            Self::Left => Align::Left,
            Self::Center => Align::Center,
            Self::Right => Align::Right,
        }
    }
}

/// Le fond qu'écrit `text` : une couleur, ou aucun pour `"none"`.
fn background(text: &str) -> Result<Option<Rgba>, ToolError> {
    if text == NONE {
        return Ok(None);
    }
    color(text, "style.background").map(Some)
}

/// La couleur qu'écrit `text`, par la lecture du domaine.
///
/// Le code est celui du domaine, `invalid_color`, et le détail celui de la
/// frontière : un style porte jusqu'à quatre couleurs, et la phrase du
/// domaine, qui cite le texte refusé, ne dit pas laquelle il faut corriger.
pub(super) fn color(text: &str, parameter: &'static str) -> Result<Rgba, ToolError> {
    text.parse::<Rgba>()
        .map_err(|refusal| ToolError::from(refusal).with_details(json!({ "parameter": parameter })))
}
