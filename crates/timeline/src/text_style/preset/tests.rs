use super::super::Align;
use super::recipe::{BLACK, INK, WHITE, YELLOW, rgba};
use super::*;

/// Un titre de 80 pixels, centré, sans rien autour.
fn plain() -> TextStyle {
    TextStyle {
        font_family: "Noto Sans".to_owned(),
        size_px: 80,
        color: rgba(0x10, 0x20, 0x30, 0xff),
        outline: None,
        background: None,
        align: Align::Left,
        finish: Finish::default(),
    }
}

/// Le titre « STEP 1 » de l'épisode : jaune plein, coins ronds, texte
/// presque noir.
fn badge_like() -> TextStyle {
    let mut style = plain();
    style.size_px = 96;
    style.color = INK;
    style.background = Some(YELLOW);
    style.finish.box_padding_px = 34;
    style.finish.box_radius_px = 40;
    style
}

#[test]
fn a_preset_keeps_the_family_the_size_and_the_alignment() {
    for preset in TextPreset::ALL {
        let styled = preset.apply(&plain());
        assert_eq!(styled.font_family, "Noto Sans", "{preset:?}");
        assert_eq!(styled.size_px, 80, "{preset:?}");
        assert_eq!(styled.align, Align::Left, "{preset:?}");
    }
}

#[test]
fn tiktok_is_white_bold_with_a_black_outline_a_fifteenth_of_the_size() {
    let styled = TextPreset::Tiktok.apply(&plain());
    assert_eq!(styled.color, WHITE);
    assert_eq!(
        styled.outline,
        Some(Outline {
            color: BLACK,
            width_px: 5
        })
    );
    assert!(styled.finish.bold);
    assert_eq!(styled.background, None);
}

#[test]
fn the_default_shadow_is_soft_short_and_partly_transparent() {
    let styled = TextPreset::Episode.apply(&plain());
    let shadow = styled
        .finish
        .shadow
        .map(|s| (s.color.a < 0xff, s.offset_x_px, s.offset_y_px, s.blur_px));
    assert_eq!(shadow, Some((true, 4, 4, 5)));
}

#[test]
fn the_classic_subtitle_sits_on_a_box_padded_by_a_third_of_the_size() {
    let styled = TextPreset::ClassicSubtitle.apply(&plain());
    assert_eq!(styled.background, Some(rgba(0, 0, 0, 0xb3)));
    assert_eq!(styled.finish.box_padding_px, 28);
    assert_eq!((styled.outline, styled.finish.shadow), (None, None));
}

#[test]
fn the_youtube_title_is_yellow_bold_and_casts_a_shadow_down_right() {
    let styled = TextPreset::YoutubeTitle.apply(&plain());
    assert_eq!(styled.color, rgba(0xff, 0xe1, 0x4d, 0xff));
    assert!(styled.finish.bold);
    let shadow = styled.finish.shadow.map(|s| (s.offset_x_px, s.offset_y_px));
    assert_eq!(shadow, Some((5, 5)));
}

#[test]
fn the_badge_is_dark_text_on_a_full_rounded_yellow_box_without_outline_nor_shadow() {
    let styled = TextPreset::Badge.apply(&plain());
    assert_eq!((styled.color, styled.background), (INK, Some(YELLOW)));
    assert_eq!((styled.outline, styled.finish.shadow), (None, None));
    assert_eq!(styled.finish.box_padding_px, 28);
    assert_eq!(styled.finish.box_radius_px, 16);
    assert_eq!(
        styled.finish.box_outline.map(|o| (o.color, o.width_px)),
        Some((BLACK, 3))
    );
}

#[test]
fn the_pill_is_dark_text_on_a_full_white_box_rounded_end_to_end() {
    let styled = TextPreset::Pill.apply(&plain());
    assert_eq!((styled.color, styled.background), (INK, Some(WHITE)));
    assert_eq!((styled.outline, styled.finish.shadow), (None, None));
    assert_eq!(styled.finish.box_radius_px, 80);
}

#[test]
fn a_preset_without_a_box_keeps_the_box_in_place_and_adds_no_outline_nor_shadow() {
    let styled = TextPreset::Episode.apply(&badge_like());
    assert_eq!(styled.background, Some(YELLOW));
    assert_eq!(styled.color, INK);
    assert_eq!(styled.finish.box_padding_px, 34);
    assert_eq!(styled.finish.box_radius_px, 40);
    assert_eq!((styled.outline, styled.finish.shadow), (None, None));
}

#[test]
fn a_tiny_size_still_gives_one_pixel_of_outline_and_shadow() {
    let mut tiny = plain();
    tiny.size_px = 6;
    let styled = TextPreset::Minimal.apply(&tiny);
    let shadow = styled.finish.shadow.map(|s| (s.offset_x_px, s.offset_y_px));
    assert_eq!(shadow, Some((1, 1)));
    assert_eq!(
        TextPreset::Tiktok.apply(&tiny).outline.map(|o| o.width_px),
        Some(1)
    );
}

#[test]
fn applying_a_preset_twice_changes_nothing_more() {
    for preset in TextPreset::ALL {
        let once = preset.apply(&plain());
        assert_eq!(preset.apply(&once), once, "{preset:?}");
    }
}

#[test]
fn the_default_box_padding_is_thirty_five_hundredths_of_the_size() {
    assert_eq!(default_box_padding(96), 33);
    assert_eq!(default_box_padding(2), 1);
}
