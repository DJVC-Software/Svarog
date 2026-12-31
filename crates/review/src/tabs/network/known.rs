//! Les réseaux que la fenêtre reconnaît, sous le nom que Buffer leur donne
//! dans `service` (en minuscules, `twitter` pour X), et pour ceux que
//! Buffer ne publie pas, sous leur nom en minuscules, sans espace.
//!
//! Couleur et logo viennent de Simple Icons 16.41.0 (CC0-1.0, voir
//! `NOTICE-TIERS.md`) : la couleur de marque telle qu'elle la donne, que
//! `legible.rs` éclaircit pour le thème sombre, et le tracé SVG tel quel.
//! `LinkedIn`, Google Business, `Lemon8` et Douyin n'y ont pas de logo
//! (`LinkedIn` l'a fait retirer) : ils gardent la pastille, dans la couleur
//! de leur marque.
//!
//! `TikTok` et Douyin, noirs chez Simple Icons, prennent le cyan de leur
//! logo : en noir, éclaircis au gris des textes comme X, leurs courbes se
//! confondraient avec celles de X dans les graphiques par compte.

use egui::Color32;

/// Un réseau reconnu.
pub(super) struct Known {
    /// Le nom que Buffer, ou l'usage, lui donne.
    pub service: &'static str,
    /// Son nom d'usage.
    pub name: &'static str,
    /// Sa couleur de marque, avant éclaircissement.
    pub brand: Color32,
    /// Son tracé SVG, carré de 24, quand Simple Icons en a un.
    pub logo: Option<&'static str>,
}

/// Un réseau dont Simple Icons porte le logo, sous `logos/<fichier>.svg`.
macro_rules! drawn {
    ($service:literal, $name:literal, $rgb:expr, $file:literal) => {
        Known {
            service: $service,
            name: $name,
            brand: Color32::from_rgb($rgb[0], $rgb[1], $rgb[2]),
            logo: Some(include_str!(concat!("logos/", $file, ".svg"))),
        }
    };
}

/// Un réseau sans logo : sa pastille.
macro_rules! dotted {
    ($service:literal, $name:literal, $rgb:expr) => {
        Known {
            service: $service,
            name: $name,
            brand: Color32::from_rgb($rgb[0], $rgb[1], $rgb[2]),
            logo: None,
        }
    };
}

/// Tous les réseaux reconnus.
pub(super) const KNOWN: [Known; 34] = [
    drawn!("tiktok", "TikTok", [0x25, 0xF4, 0xEE], "tiktok"),
    drawn!("instagram", "Instagram", [0xFF, 0x00, 0x69], "instagram"),
    drawn!("twitter", "X", [0x00, 0x00, 0x00], "x"),
    drawn!("youtube", "YouTube", [0xFF, 0x00, 0x00], "youtube"),
    drawn!("facebook", "Facebook", [0x08, 0x66, 0xFF], "facebook"),
    dotted!("linkedin", "LinkedIn", [0x0A, 0x66, 0xC2]),
    drawn!("threads", "Threads", [0x00, 0x00, 0x00], "threads"),
    drawn!("bluesky", "Bluesky", [0x11, 0x85, 0xFE], "bluesky"),
    drawn!("pinterest", "Pinterest", [0xBD, 0x08, 0x1C], "pinterest"),
    drawn!("mastodon", "Mastodon", [0x63, 0x64, 0xFF], "mastodon"),
    dotted!("googlebusiness", "Google Business", [0x42, 0x85, 0xF4]),
    drawn!("snapchat", "Snapchat", [0xFF, 0xFC, 0x00], "snapchat"),
    drawn!("reddit", "Reddit", [0xFF, 0x45, 0x00], "reddit"),
    drawn!("twitch", "Twitch", [0x91, 0x46, 0xFF], "twitch"),
    drawn!("kick", "Kick", [0x53, 0xFC, 0x19], "kick"),
    drawn!("discord", "Discord", [0x58, 0x65, 0xF2], "discord"),
    drawn!("telegram", "Telegram", [0x26, 0xA5, 0xE4], "telegram"),
    drawn!("whatsapp", "WhatsApp", [0x25, 0xD3, 0x66], "whatsapp"),
    drawn!("tumblr", "Tumblr", [0x36, 0x46, 0x5D], "tumblr"),
    drawn!("vimeo", "Vimeo", [0x1A, 0xB7, 0xEA], "vimeo"),
    drawn!(
        "dailymotion",
        "Dailymotion",
        [0x0A, 0x0A, 0x0A],
        "dailymotion"
    ),
    drawn!("rumble", "Rumble", [0x85, 0xC7, 0x42], "rumble"),
    dotted!("lemon8", "Lemon8", [0xFF, 0xE6, 0x00]),
    drawn!("vk", "VK", [0x00, 0x77, 0xFF], "vk"),
    drawn!("weibo", "Weibo", [0xE6, 0x16, 0x2D], "sinaweibo"),
    dotted!("douyin", "Douyin", [0x25, 0xF4, 0xEE]),
    drawn!("bilibili", "Bilibili", [0x00, 0xA1, 0xD6], "bilibili"),
    drawn!("substack", "Substack", [0xFF, 0x67, 0x19], "substack"),
    drawn!("medium", "Medium", [0x00, 0x00, 0x00], "medium"),
    drawn!("patreon", "Patreon", [0x00, 0x00, 0x00], "patreon"),
    drawn!("spotify", "Spotify", [0x1E, 0xD7, 0x60], "spotify"),
    drawn!("soundcloud", "SoundCloud", [0xFF, 0x55, 0x00], "soundcloud"),
    drawn!("behance", "Behance", [0x17, 0x69, 0xFF], "behance"),
    drawn!("dribbble", "Dribbble", [0xEA, 0x4C, 0x89], "dribbble"),
];

/// Le réseau que `service` nomme ; `x`, le nom que le convertisseur donne,
/// est le `twitter` de Buffer.
pub(super) fn find(service: &str) -> Option<&'static Known> {
    let service = if service == "x" { "twitter" } else { service };
    KNOWN.iter().find(|known| known.service == service)
}
