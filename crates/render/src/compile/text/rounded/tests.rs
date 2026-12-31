use svarog_timeline::{Align, Finish, Outline, Rgba};

use super::*;

const YELLOW: Rgba = Rgba {
    r: 0xff,
    g: 0xd4,
    b: 0,
    a: 0xff,
};
const BLACK: Rgba = Rgba {
    r: 0,
    g: 0,
    b: 0,
    a: 0xff,
};

/// Le bandeau des épisodes : fond jaune, marge 40, rayon 28, contour
/// noir de 7 si `outlined`.
fn banner(outlined: bool) -> TextStyle {
    TextStyle {
        font_family: "DejaVu Sans".to_owned(),
        size_px: 80,
        color: BLACK,
        outline: None,
        background: Some(YELLOW),
        align: Align::Center,
        finish: Finish {
            box_padding_px: 40,
            box_radius_px: 28,
            box_outline: outlined.then_some(Outline {
                color: BLACK,
                width_px: 7,
            }),
            ..Finish::default()
        },
    }
}

#[test]
fn a_square_box_without_outline_is_left_to_drawtext() {
    let mut square = banner(false);
    square.finish.box_radius_px = 0;
    assert!(rounded(&square).is_empty());
}

#[test]
fn a_rounded_box_is_one_layer_of_its_colour_padding_and_radius() {
    assert_eq!(
        rounded(&banner(false)),
        [Rounded {
            color: YELLOW,
            padding: 40,
            radius: 28,
        }]
    );
}

#[test]
fn an_outline_lies_under_a_fill_set_back_by_its_width() {
    assert_eq!(
        rounded(&banner(true)),
        [
            Rounded {
                color: BLACK,
                padding: 40,
                radius: 28,
            },
            Rounded {
                color: YELLOW,
                padding: 33,
                radius: 21,
            },
        ]
    );
}

#[test]
fn without_a_background_nothing_is_drawn() {
    let mut bare = banner(true);
    bare.background = None;
    assert!(rounded(&bare).is_empty());
}
