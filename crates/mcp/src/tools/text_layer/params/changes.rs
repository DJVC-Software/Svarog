//! Les champs du style qu'une écriture change, chaque valeur jugée, et
//! leur pose sur un style.
//!
//! `update` les tire de `StylePatch` et les pose sur le style en place ;
//! `create` les tire des champs facultatifs de `StyleParams` et les pose
//! sur le style de base, après le modèle s'il y en a un (SV-423) : un
//! champ nommé passe toujours après le modèle.

use svarog_timeline::{Align, Outline, Rgba, Shadow, TextStyle, default_box_padding};

/// Ce qu'une écriture fait d'un champ du style qui peut manquer.
pub(in crate::tools::text_layer) enum Change<T> {
    /// Le garder tel qu'il est.
    Keep,
    /// Le retirer.
    Remove,
    /// Le remplacer.
    Set(T),
}

/// Les champs du style qu'une écriture change, chaque valeur jugée ;
/// `None` et [`Change::Keep`] gardent la valeur en place.
pub(in crate::tools::text_layer) struct StyleChanges {
    /// Famille de police neuve.
    pub(in crate::tools::text_layer) font_family: Option<String>,
    /// Corps neuf.
    pub(in crate::tools::text_layer) size_px: Option<u16>,
    /// Couleur neuve des glyphes.
    pub(in crate::tools::text_layer) color: Option<Rgba>,
    /// Contour.
    pub(in crate::tools::text_layer) outline: Change<Outline>,
    /// Fond.
    pub(in crate::tools::text_layer) background: Change<Rgba>,
    /// Alignement neuf.
    pub(in crate::tools::text_layer) align: Option<Align>,
    /// Gras, ou maigre.
    pub(in crate::tools::text_layer) bold: Option<bool>,
    /// Ombre portée.
    pub(in crate::tools::text_layer) shadow: Change<Shadow>,
    /// Interligne neuf.
    pub(in crate::tools::text_layer) line_spacing_px: Option<u16>,
    /// Marge neuve du fond.
    pub(in crate::tools::text_layer) box_padding_px: Option<u16>,
    /// Rayon neuf des coins du fond (SV-427).
    pub(in crate::tools::text_layer) box_radius_px: Option<u16>,
    /// Contour du fond (SV-427).
    pub(in crate::tools::text_layer) box_outline: Change<Outline>,
}

impl StyleChanges {
    /// Rien à changer : tout est absent.
    pub(in crate::tools::text_layer) const fn is_empty(&self) -> bool {
        self.font_family.is_none()
            && self.size_px.is_none()
            && self.color.is_none()
            && matches!(self.outline, Change::Keep)
            && matches!(self.background, Change::Keep)
            && self.align.is_none()
            && self.bold.is_none()
            && matches!(self.shadow, Change::Keep)
            && self.line_spacing_px.is_none()
            && self.box_padding_px.is_none()
            && self.box_radius_px.is_none()
            && matches!(self.box_outline, Change::Keep)
    }

    /// Pose les champs nommés sur `style`, et eux seuls — sauf la marge
    /// d'un fond neuf qui n'en avait pas : 0,35 × le corps (SV-478), un
    /// fond collé aux glyphes n'étant jamais voulu.
    pub(in crate::tools::text_layer) fn apply(self, style: &mut TextStyle) {
        let unpadded = matches!(self.background, Change::Set(_))
            && self.box_padding_px.is_none()
            && style.finish.box_padding_px == 0;
        let finish = &mut style.finish;
        set(&mut style.font_family, self.font_family);
        set(&mut style.size_px, self.size_px);
        set(&mut style.color, self.color);
        self.outline.apply(&mut style.outline);
        self.background.apply(&mut style.background);
        set(&mut style.align, self.align);
        set(&mut finish.bold, self.bold);
        self.shadow.apply(&mut finish.shadow);
        set(&mut finish.line_spacing_px, self.line_spacing_px);
        set(&mut finish.box_padding_px, self.box_padding_px);
        set(&mut finish.box_radius_px, self.box_radius_px);
        self.box_outline.apply(&mut finish.box_outline);
        if unpadded {
            style.finish.box_padding_px = default_box_padding(style.size_px);
        }
    }
}

/// `slot` remplacé par `value` s'il y en a une.
fn set<T>(slot: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *slot = value;
    }
}

impl<T> Change<T> {
    /// Une valeur demandée : `None` retire, `Some` remplace.
    pub(in crate::tools::text_layer) fn of(asked: Option<T>) -> Self {
        asked.map_or(Self::Remove, Self::Set)
    }

    /// Pose le changement sur un champ qui peut manquer.
    fn apply(self, slot: &mut Option<T>) {
        match self {
            Self::Keep => {}
            Self::Remove => *slot = None,
            Self::Set(value) => *slot = Some(value),
        }
    }
}
