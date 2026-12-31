//! Ce qu'un [`TextStyle`] donne à `drawtext` : la couleur des glyphes,
//! l'alignement des lignes, le trait, le fond, sa marge, l'ombre et
//! l'interligne (SV-423).
//!
//! ```text
//! fontcolor=0xffffffff:text_align=center:borderw=2:bordercolor=0x000000ff
//! :box=1:boxcolor=0x000000b3:boxborderw=12:shadowcolor=0x000000cc:shadowx=4:shadowy=4
//! ```
//!
//! Les options neuves s'écrivent **après** celles d'avant, et seulement
//! quand le style les porte : un calque d'avant ce ticket garde son graphe
//! à l'octet.
//!
//! Le corps et la famille ne passent pas par ici : le premier s'écrit tel
//! quel, la seconde est résolue en fichier avant (`fonts.rs`).

use svarog_timeline::{Align, Rgba, TextStyle};

use super::pass::Pass;

/// Le trait de `pass`, puis, si elle les porte, le fond du bloc, sa marge,
/// l'ombre ; l'interligne en dernier, que chaque passe garde pour que ses
/// glyphes tombent sur ceux de l'autre.
pub(super) fn decorations(style: &TextStyle, pass: Pass) -> Vec<(String, String)> {
    let mut drawn = Vec::new();
    if let Some((width, ink)) = pass.stroke {
        drawn.push(("borderw".to_owned(), width.to_string()));
        drawn.push(("bordercolor".to_owned(), color(ink)));
    }
    let finish = style.finish;
    if let Some(background) = style.background.filter(|_| pass.dressed) {
        drawn.push(("box".to_owned(), "1".to_owned()));
        drawn.push(("boxcolor".to_owned(), color(background)));
        if finish.box_padding_px > 0 {
            drawn.push(("boxborderw".to_owned(), finish.box_padding_px.to_string()));
        }
    }
    if let Some(shadow) = finish.shadow.filter(|_| pass.dressed) {
        drawn.push(("shadowcolor".to_owned(), color(shadow.color)));
        drawn.push(("shadowx".to_owned(), shadow.offset_x_px.to_string()));
        drawn.push(("shadowy".to_owned(), shadow.offset_y_px.to_string()));
    }
    if finish.line_spacing_px > 0 {
        drawn.push((
            "line_spacing".to_owned(),
            finish.line_spacing_px.to_string(),
        ));
    }
    drawn
}

/// La couleur telle qu'`av_parse_color` la lit : `0xRRGGBBAA`, l'opacité
/// écrite même pleine, comme le domaine l'écrit en `#rrggbbaa`.
pub(super) fn color(color: Rgba) -> String {
    format!(
        "0x{:02x}{:02x}{:02x}{:02x}",
        color.r, color.g, color.b, color.a
    )
}

/// L'alignement des lignes dans le bloc : `text_align` de `drawtext`, qui
/// range les lignes d'un texte multiligne les unes sous les autres sans
/// déplacer le bloc (mesuré sur ffmpeg 9.0.1, sans `boxw`).
pub(super) const fn aligned(align: Align) -> &'static str {
    match align {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
    }
}

#[cfg(test)]
mod tests {
    use svarog_timeline::{Finish, Outline, Shadow};

    use super::*;

    /// La passe unique d'un style : son contour, son ombre et son fond.
    fn single(style: &TextStyle) -> Vec<(String, String)> {
        let stroke = style
            .outline
            .map(|outline| (outline.width_px, outline.color));
        decorations(
            style,
            Pass {
                stroke,
                dressed: true,
            },
        )
    }

    fn pairs(written: &[(&str, &str)]) -> Vec<(String, String)> {
        written
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    const BLACK: Rgba = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };

    /// Un style nu : ni contour ni fond.
    fn plain() -> TextStyle {
        TextStyle {
            font_family: "DejaVu Sans".to_owned(),
            size_px: 48,
            color: BLACK,
            outline: None,
            background: None,
            align: Align::Center,
            finish: svarog_timeline::Finish::default(),
        }
    }

    #[test]
    fn a_colour_is_written_with_its_opacity_even_when_full() {
        assert_eq!(color(BLACK), "0x000000ff");
        assert_eq!(
            color(Rgba {
                r: 0xff,
                g: 0x80,
                b: 0,
                a: 0xcc,
            }),
            "0xff8000cc"
        );
    }

    #[test]
    fn a_style_without_outline_or_background_draws_nothing_around_the_text() {
        assert!(single(&plain()).is_empty());
    }

    #[test]
    fn an_outline_gives_its_width_and_its_colour() {
        let mut style = plain();
        style.outline = Some(Outline {
            color: BLACK,
            width_px: 2,
        });
        assert_eq!(
            single(&style),
            [
                ("borderw".to_owned(), "2".to_owned()),
                ("bordercolor".to_owned(), "0x000000ff".to_owned()),
            ]
        );
    }

    #[test]
    fn a_background_opens_the_box_and_gives_its_colour() {
        let mut style = plain();
        style.background = Some(Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 0xcc,
        });
        assert_eq!(
            single(&style),
            [
                ("box".to_owned(), "1".to_owned()),
                ("boxcolor".to_owned(), "0x000000cc".to_owned()),
            ]
        );
    }

    #[test]
    fn a_padded_background_writes_its_margin_after_its_colour() {
        let mut style = plain();
        style.background = Some(BLACK);
        style.finish.box_padding_px = 12;
        assert_eq!(
            single(&style),
            pairs(&[
                ("box", "1"),
                ("boxcolor", "0x000000ff"),
                ("boxborderw", "12")
            ])
        );
    }

    #[test]
    fn a_margin_without_a_background_draws_nothing() {
        let mut style = plain();
        style.finish.box_padding_px = 12;
        assert!(single(&style).is_empty());
    }

    #[test]
    fn a_shadow_gives_its_colour_and_both_offsets() {
        let mut style = plain();
        style.finish.shadow = Some(Shadow {
            color: Rgba { a: 0x80, ..BLACK },
            offset_x_px: 4,
            offset_y_px: -3,
            blur_px: 0,
        });
        assert_eq!(
            single(&style),
            pairs(&[
                ("shadowcolor", "0x00000080"),
                ("shadowx", "4"),
                ("shadowy", "-3")
            ])
        );
    }

    #[test]
    fn a_bare_pass_keeps_the_line_spacing_but_not_the_shadow_nor_the_box() {
        let mut style = plain();
        style.background = Some(BLACK);
        style.finish = Finish {
            shadow: Some(Shadow {
                color: BLACK,
                offset_x_px: 2,
                offset_y_px: 2,
                blur_px: 0,
            }),
            line_spacing_px: 6,
            ..Finish::default()
        };
        let bare = Pass {
            stroke: Some((2, BLACK)),
            dressed: false,
        };
        assert_eq!(
            decorations(&style, bare),
            pairs(&[
                ("borderw", "2"),
                ("bordercolor", "0x000000ff"),
                ("line_spacing", "6")
            ])
        );
    }

    #[test]
    fn each_alignment_is_written_as_drawtext_names_it() {
        assert_eq!(aligned(Align::Left), "left");
        assert_eq!(aligned(Align::Center), "center");
        assert_eq!(aligned(Align::Right), "right");
    }
}
