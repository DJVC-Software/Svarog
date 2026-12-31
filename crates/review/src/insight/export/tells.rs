//! Le réseau d'un export (SV-440), par les libellés que lui seul
//! emploie, sinon par le domaine de ses liens.

use super::columns::folded;

/// Les libellés repliés que l'export d'un seul réseau emploie.
const TELLS: [(&str, &[&str]); 3] = [
    (
        "youtube",
        &[
            "video publish time",
            "heure de publication de la video",
            "average percentage viewed",
            "watch time",
            "duree de visionnage",
            "stayed to watch",
            "impressions click through rate",
            "average views per viewer",
        ],
    ),
    (
        "tiktok",
        &[
            "watched full video",
            "video regardee en entier",
            "total play time",
            "for you",
            "pour toi",
            "personal profile",
            "profil personnel",
        ],
    ),
    (
        "instagram",
        &[
            "permalink",
            "lien permanent",
            "post type",
            "type de publication",
            "account username",
            "nom d utilisateur du compte",
            "skip rate",
            "taux de saut",
        ],
    ),
];

/// Le réseau d'un export, par les libellés que lui seul emploie, sinon par
/// le domaine de ses liens.
pub(super) fn network(headers: &[String], links: &[&str]) -> Option<&'static str> {
    let headers: Vec<String> = headers.iter().map(|h| folded(h)).collect();
    let told = TELLS.iter().find(|(_, tells)| {
        headers
            .iter()
            .any(|header| tells.iter().any(|tell| header.starts_with(tell)))
    });
    told.map(|(network, _)| *network).or_else(|| {
        let domain = |name: &str| links.iter().any(|link| link.contains(name));
        ["youtube", "tiktok", "instagram"]
            .into_iter()
            .find(|name| domain(name) || (*name == "youtube" && domain("youtu.be")))
    })
}
