//! Où le bloc de texte se pose : la position du calque, en fraction de
//! l'image, moins ce que son ancre retranche du bloc.
//!
//! ```text
//! x=w*1/2-text_w/2:y=h*9/10-text_h
//! ```
//!
//! `w` et `h` sont les dimensions de l'image que `drawtext` reçoit,
//! `text_w` et `text_h` celles du bloc dessiné : rien ici ne connaît la
//! résolution du rendu, et un calque posé aux `9/10` de la hauteur y
//! reste quelle que soit la sortie — c'est ce que le domaine promet en
//! rangeant la position en fractions.
//!
//! Les fractions s'écrivent telles quelles, `w*9/10` et jamais `w*0.9` :
//! l'évaluateur de ffmpeg calcule en double, et `0.9` y serait déjà une
//! valeur approchée quand `9/10` ne l'est pas (ADR 0003). La position
//! étant un rapport d'au plus `1`, trois formes suffisent : `0`, `w`, et
//! `w*num/den` entre les deux.

use svarog_timeline::{Anchor, Ratio, TextLayer};

/// Les expressions `x` et `y` de `layer`.
pub(super) fn place(layer: &TextLayer) -> (String, String) {
    let (x, y) = layer.position();
    let (column, row) = sides(layer.anchor);
    (
        coordinate("w", "text_w", x, column),
        coordinate("h", "text_h", y, row),
    )
}

/// Le point du bloc qui se pose sur la position, sur un axe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// Le bord de tête : la gauche du bloc, ou son haut.
    Start,
    /// Le milieu du bloc.
    Middle,
    /// Le bord de queue : la droite du bloc, ou son bas.
    End,
}

/// L'ancre, lue en colonne puis en ligne.
const fn sides(anchor: Anchor) -> (Side, Side) {
    match anchor {
        Anchor::TopLeft => (Side::Start, Side::Start),
        Anchor::TopCenter => (Side::Middle, Side::Start),
        Anchor::TopRight => (Side::End, Side::Start),
        Anchor::CenterLeft => (Side::Start, Side::Middle),
        Anchor::Center => (Side::Middle, Side::Middle),
        Anchor::CenterRight => (Side::End, Side::Middle),
        Anchor::BottomLeft => (Side::Start, Side::End),
        Anchor::BottomCenter => (Side::Middle, Side::End),
        Anchor::BottomRight => (Side::End, Side::End),
    }
}

/// La coordonnée d'un axe : la dimension `image` prise à `fraction`,
/// moins ce que `side` retranche de l'étendue `block` du bloc de texte.
fn coordinate(image: &str, block: &str, fraction: Ratio, side: Side) -> String {
    let at = scaled(image, fraction);
    let back = match side {
        Side::Start => String::new(),
        Side::Middle => format!("-{block}/2"),
        Side::End => format!("-{block}"),
    };
    // Au bord de l'image, `0-text_w/2` ne dirait rien de plus que
    // `-text_w/2` : ffmpeg lit l'un comme l'autre.
    if at == "0" && !back.is_empty() {
        return back;
    }
    format!("{at}{back}")
}

/// La dimension `image` prise à `fraction` : `0` au bord, la dimension
/// entière au tout, la fraction exacte entre les deux.
fn scaled(image: &str, fraction: Ratio) -> String {
    let (num, den) = (fraction.num(), i64::from(fraction.den().get()));
    match num {
        0 => "0".to_owned(),
        num if num == den => image.to_owned(),
        num => format!("{image}*{num}/{den}"),
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{IdGen, LayerId, TextStyle, TimeRange, Timecode};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Un calque au style le plus simple : seules l'ancre et la position
    /// comptent ici.
    fn layer(anchor: Anchor, at: (Ratio, Ratio)) -> Result<TextLayer, Box<dyn StdError>> {
        let id: LayerId = IdGen::new().fresh()?;
        let range = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(1, 1)?)?;
        let style = TextStyle {
            font_family: "DejaVu Sans".to_owned(),
            size_px: 48,
            color: svarog_timeline::Rgba {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
            outline: None,
            background: None,
            align: svarog_timeline::Align::Center,
            finish: svarog_timeline::Finish::default(),
        };
        let mut layer = TextLayer::new(id, range, "Titre", style)?;
        layer.anchor = anchor;
        layer.set_position(at.0, at.1)?;
        Ok(layer)
    }

    fn ratio(num: i64, den: u32) -> Result<Ratio, Box<dyn StdError>> {
        Ok(Ratio::new(num, den)?)
    }

    #[test]
    fn a_centred_layer_pulls_the_block_back_by_half_its_extent() -> TestResult {
        let middle = (Ratio::HALF, Ratio::HALF);
        assert_eq!(
            place(&layer(Anchor::Center, middle)?),
            ("w*1/2-text_w/2".to_owned(), "h*1/2-text_h/2".to_owned())
        );
        Ok(())
    }

    #[test]
    fn a_top_left_anchor_pulls_nothing_back() -> TestResult {
        let at = (ratio(1, 4)?, ratio(1, 10)?);
        assert_eq!(
            place(&layer(Anchor::TopLeft, at)?),
            ("w*1/4".to_owned(), "h*1/10".to_owned())
        );
        Ok(())
    }

    #[test]
    fn a_bottom_right_anchor_pulls_back_the_whole_extent() -> TestResult {
        let at = (ratio(9, 10)?, ratio(9, 10)?);
        assert_eq!(
            place(&layer(Anchor::BottomRight, at)?),
            ("w*9/10-text_w".to_owned(), "h*9/10-text_h".to_owned())
        );
        Ok(())
    }

    #[test]
    fn a_lower_third_writes_the_form_of_the_fixture() -> TestResult {
        let at = (Ratio::HALF, ratio(9, 10)?);
        assert_eq!(
            place(&layer(Anchor::BottomCenter, at)?),
            ("w*1/2-text_w/2".to_owned(), "h*9/10-text_h".to_owned())
        );
        Ok(())
    }

    #[test]
    fn the_edges_of_the_image_are_written_without_a_fraction() -> TestResult {
        let corner = (ratio(0, 1)?, ratio(0, 1)?);
        assert_eq!(
            place(&layer(Anchor::TopLeft, corner)?),
            ("0".to_owned(), "0".to_owned())
        );
        let far = (ratio(1, 1)?, ratio(1, 1)?);
        assert_eq!(
            place(&layer(Anchor::BottomRight, far)?),
            ("w-text_w".to_owned(), "h-text_h".to_owned())
        );
        Ok(())
    }

    #[test]
    fn a_block_centred_on_the_edge_is_written_without_its_zero() -> TestResult {
        let corner = (ratio(0, 1)?, ratio(0, 1)?);
        assert_eq!(
            place(&layer(Anchor::Center, corner)?),
            ("-text_w/2".to_owned(), "-text_h/2".to_owned())
        );
        Ok(())
    }

    #[test]
    fn the_fraction_is_the_reduced_one_the_layer_carries() -> TestResult {
        let at = (ratio(50, 100)?, ratio(75, 100)?);
        assert_eq!(
            place(&layer(Anchor::TopLeft, at)?),
            ("w*1/2".to_owned(), "h*3/4".to_owned())
        );
        Ok(())
    }

    #[test]
    fn every_anchor_reads_its_column_then_its_row() {
        let corners = [
            (Anchor::TopLeft, (Side::Start, Side::Start)),
            (Anchor::TopCenter, (Side::Middle, Side::Start)),
            (Anchor::TopRight, (Side::End, Side::Start)),
            (Anchor::CenterLeft, (Side::Start, Side::Middle)),
            (Anchor::Center, (Side::Middle, Side::Middle)),
            (Anchor::CenterRight, (Side::End, Side::Middle)),
            (Anchor::BottomLeft, (Side::Start, Side::End)),
            (Anchor::BottomCenter, (Side::Middle, Side::End)),
            (Anchor::BottomRight, (Side::End, Side::End)),
        ];
        for (anchor, expected) in corners {
            assert_eq!(sides(anchor), expected, "{anchor:?}");
        }
    }
}
