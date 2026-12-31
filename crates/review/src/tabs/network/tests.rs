use egui::Color32;

use super::known::KNOWN;
use super::legible::contrast;
use super::{glyph, name, tint};
use crate::window::style;

/// Les réseaux que le ticket nomme, sous le nom que Buffer ou l'usage leur
/// donne.
const ASKED: [&str; 34] = [
    "tiktok",
    "instagram",
    "twitter",
    "youtube",
    "facebook",
    "linkedin",
    "threads",
    "bluesky",
    "pinterest",
    "mastodon",
    "googlebusiness",
    "snapchat",
    "reddit",
    "twitch",
    "kick",
    "discord",
    "telegram",
    "whatsapp",
    "tumblr",
    "vimeo",
    "dailymotion",
    "rumble",
    "lemon8",
    "vk",
    "weibo",
    "douyin",
    "bilibili",
    "substack",
    "medium",
    "patreon",
    "spotify",
    "soundcloud",
    "behance",
    "dribbble",
];

/// Ceux dont Simple Icons n'a pas de logo : `LinkedIn` l'a fait retirer, les
/// trois autres n'y sont pas.
const WITHOUT_LOGO: [&str; 4] = ["linkedin", "googlebusiness", "lemon8", "douyin"];

#[test]
fn buffer_services_get_their_usual_name() {
    assert_eq!(name("twitter"), "X");
    assert_eq!(name("x"), "X");
    assert_eq!(name("tiktok"), "TikTok");
    assert_eq!(name("googlebusiness"), "Google Business");
}

#[test]
fn an_unknown_network_keeps_its_buffer_name_and_a_grey_dot() {
    assert_eq!(name("startPage"), "startPage");
    let [r, g, b, _] = tint("startPage").to_array();
    assert!(r == g && g == b, "gris attendu : {r} {g} {b}");
}

#[test]
fn every_asked_network_has_a_name_a_colour_and_a_logo() {
    for service in ASKED {
        let known = KNOWN.iter().find(|known| known.service == service);
        assert!(known.is_some(), "{service} n'est pas reconnu");
        let Some(known) = known else { continue };
        assert_ne!(known.name, service, "{service} sans nom d'usage");
        assert_ne!(tint(service), tint("inconnu"), "{service} sans couleur");
        let drawn = known.logo.is_some();
        assert_eq!(drawn, !WITHOUT_LOGO.contains(&service), "{service}");
    }
    assert_eq!(KNOWN.len(), ASKED.len());
}

#[test]
fn every_logo_is_a_single_path_in_a_square_of_24() {
    for known in KNOWN.iter().filter(|known| known.logo.is_some()) {
        let svg = known.logo.unwrap_or_default();
        assert!(svg.contains("viewBox=\"0 0 24 24\""), "{}", known.service);
        assert_eq!(svg.matches("<path").count(), 1, "{}", known.service);
    }
}

#[test]
fn every_logo_is_drawn_with_ink_and_empty_corners() {
    for known in KNOWN.iter().filter(|known| known.logo.is_some()) {
        let svg = known.logo.unwrap_or_default();
        let image = glyph::raster(svg, 32);
        let inked = image.map_or(0, |image| {
            image.pixels.iter().filter(|p| p.a() > 128).count()
        });
        assert!(inked > 32, "{} : {inked} pixels pleins", known.service);
        assert!(inked < 32 * 32, "{} : tout plein", known.service);
    }
}

#[test]
fn every_network_colour_reads_on_the_dark_cards() {
    for known in &KNOWN {
        let shown = tint(known.service);
        let ratio = contrast(shown, style::BAR);
        assert!(ratio >= 4.5, "{} : {ratio}", known.service);
    }
}

#[test]
fn a_black_brand_turns_to_the_text_grey_and_a_light_one_stays() {
    assert_eq!(tint("twitter"), Color32::from_gray(230));
    assert_eq!(tint("snapchat"), Color32::from_rgb(0xFF, 0xFC, 0x00));
}
