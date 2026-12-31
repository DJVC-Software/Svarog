//! L'apparence d'un style ASS, champ par champ.

use super::*;

/// Une police qu'on ne connaît que par son nom.
fn font(family: &str) -> Font<'_> {
    static NONE: FaceMetrics = FaceMetrics {
        units_per_em: 0,
        line_units: 0,
        weight: 0,
        advances: std::collections::BTreeMap::new(),
    };
    Font {
        family,
        face: &NONE,
    }
}

fn fields(preset: Option<TextPreset>, size: u32, family: &str) -> String {
    look(preset, size, font(family)).fields
}

#[test]
fn without_a_preset_the_fields_are_those_of_before() {
    assert_eq!(
        fields(None, 48, "DejaVu Sans"),
        "&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2"
    );
}

#[test]
fn a_colour_is_written_blue_green_red_with_its_opacity_inverted() {
    assert_eq!(
        colour(Rgba {
            r: 0xff,
            g: 0xe1,
            b: 0x4d,
            a: 0xff
        }),
        "&H004DE1FF"
    );
    assert_eq!(
        colour(Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 0xb3
        }),
        "&H4C000000"
    );
}

#[test]
fn tiktok_is_bold_white_with_a_sharp_black_outline_and_a_soft_shadow_apart() {
    let look = look(Some(TextPreset::Tiktok), 80, font("DejaVu Sans"));
    assert_eq!(
        look.fields,
        "&H00FFFFFF,&H000000FF,&H00000000,&HFF000000,-1,0,0,0,100,100,0,0,1,5,0,2"
    );
    assert_eq!(
        look.shade,
        Some(Shade {
            fields: "&H66000000,&H000000FF,&H66000000,&HFF000000,-1,0,0,0,100,100,0,0,1,5,0,2"
                .to_owned(),
            offset: (4, 4),
            blur: 5,
        })
    );
}

#[test]
fn the_classic_subtitle_draws_an_opaque_box_with_its_margin_and_no_shadow() {
    assert_eq!(
        fields(Some(TextPreset::ClassicSubtitle), 80, "DejaVu Sans"),
        "&H00FFFFFF,&H000000FF,&H4C000000,&HFF000000,0,0,0,0,100,100,0,0,3,28,0,2"
    );
}

#[test]
fn a_black_family_is_never_made_bolder_and_its_outline_is_capped() {
    assert_eq!(
        fields(Some(TextPreset::Episode), 120, "Montserrat Black"),
        "&H00FFFFFF,&H000000FF,&H00000000,&HFF000000,0,0,0,0,100,100,0,0,1,5,0,2"
    );
}
