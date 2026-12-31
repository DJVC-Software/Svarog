//! Les colonnes des exports que Svarog lit (SV-440), par leurs libellés
//! connus en anglais et en français ; `docs/analyse/exports-reseaux.md` dit
//! d'où ils viennent et ce qui reste à confirmer sur un vrai fichier.
//!
//! Un libellé se compare replié : minuscules, sans accent, sans
//! ponctuation ni unité entre parenthèses (« Average percentage viewed (%) »
//! devient « average percentage viewed »). Une colonne qu'aucun libellé
//! ne nomme est ignorée, et dite.

use super::reading::fold;

/// Ce qu'une colonne porte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Column {
    Id,
    Link,
    Title,
    Published,
    Seconds,
    Percent,
    Chose,
    /// Le taux de saut d'Instagram (SV-460).
    Skip,
    /// La rétention à 3 s (SV-460).
    Hold,
    Completion,
    Rewatch,
    Followers,
    /// Une source de trafic, par son nom à l'écran.
    Source(&'static str),
}

/// Les libellés repliés de chaque colonne.
const LABELS: [(Column, &[&str]); 12] = [
    (
        Column::Id,
        &[
            "content",
            "contenu",
            "video id",
            "id de la video",
            "post id",
            "identifiant de la publication",
            "id de la publication",
            "media id",
        ],
    ),
    (
        Column::Link,
        &[
            "video link",
            "lien de la video",
            "permalink",
            "lien permanent",
            "link",
            "lien",
            "url",
            "post link",
            "lien de la publication",
        ],
    ),
    (
        Column::Title,
        &[
            "video title",
            "titre de la video",
            "title",
            "titre",
            "description",
            "caption",
            "legende",
            "video description",
        ],
    ),
    (
        Column::Published,
        &[
            "video publish time",
            "heure de publication de la video",
            "publish time",
            "heure de publication",
            "post time",
            "posted on",
            "date posted",
            "date de publication",
            "publie le",
            "create time",
            "date",
        ],
    ),
    (
        Column::Seconds,
        &[
            "average view duration",
            "duree moyenne de visionnage",
            "duree moyenne des vues",
            "average watch time",
            "temps de visionnage moyen",
            "average watch time sec",
            "duree moyenne de visionnage sec",
            "avg watch time",
        ],
    ),
    (
        Column::Percent,
        &[
            "average percentage viewed",
            "pourcentage moyen de visionnage",
            "pourcentage moyen regarde",
            "pourcentage moyen vu",
            "average percent viewed",
        ],
    ),
    (
        Column::Chose,
        &[
            "stayed to watch",
            "ont choisi de regarder",
            "choisi de regarder",
            "chose to view",
            "viewed vs swiped away",
            "viewed",
            "regardees",
            "restes pour regarder",
        ],
    ),
    (
        Column::Skip,
        &[
            "skip rate",
            "taux de saut",
            "reels skip rate",
            "taux de saut des reels",
        ],
    ),
    (
        Column::Hold,
        &[
            "3 second retention",
            "retention at 3 seconds",
            "3s retention",
            "retention a 3 s",
            "retention a 3 secondes",
        ],
    ),
    (
        Column::Completion,
        &[
            "watched full video",
            "video regardee en entier",
            "full video watch rate",
            "taux de visionnage complet",
            "completion rate",
            "regardee en entier",
            "watched full video rate",
        ],
    ),
    (
        Column::Rewatch,
        &[
            "average views per viewer",
            "nombre moyen de vues par spectateur",
            "vues moyennes par spectateur",
            "moyenne des vues par spectateur",
        ],
    ),
    (
        Column::Followers,
        &[
            "subscribers",
            "abonnes",
            "subscribers gained",
            "abonnes obtenus",
            "new followers",
            "nouveaux abonnes",
            "follows",
            "followers gained",
            "abonnes gagnes",
        ],
    ),
];

/// Les sources de trafic de `TikTok`, repliées, et leur nom à l'écran.
const SOURCES: [(&[&str], &str); 7] = [
    (&["for you", "pour toi", "for you feed"], "Pour toi"),
    (
        &["personal profile", "profil personnel", "profile", "profil"],
        "Profil",
    ),
    (
        &["following", "abonnements", "following feed"],
        "Abonnements",
    ),
    (&["search", "recherche"], "Recherche"),
    (&["sound", "son", "sons"], "Son"),
    (&["hashtag", "hashtags"], "Hashtag"),
    (&["other", "autre", "autres"], "Autre"),
];

/// Les débuts d'un libellé de source de trafic, qu'on retire.
const SOURCE_PREFIXES: [&str; 4] = [
    "traffic source ",
    "sources de trafic ",
    "source de trafic ",
    "trafic ",
];

/// Ce que porte la colonne de libellé `header`, s'il est connu.
pub(super) fn column(header: &str) -> Option<Column> {
    let folded = folded(header);
    let known = LABELS
        .iter()
        .find(|(_, labels)| labels.contains(&folded.as_str()))
        .map(|(column, _)| *column);
    known.or_else(|| {
        let bare = SOURCE_PREFIXES
            .iter()
            .find_map(|prefix| folded.strip_prefix(prefix))
            .unwrap_or(&folded);
        SOURCES
            .iter()
            .find(|(labels, _)| labels.contains(&bare))
            .map(|(_, name)| Column::Source(name))
    })
}

/// `header` replié : minuscules, sans accent, sans ce qui est entre
/// parenthèses, les mots séparés d'une espace.
pub(super) fn folded(header: &str) -> String {
    let mut depth = 0_u32;
    let bare: String = fold(header)
        .chars()
        .filter(|c| {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ => return depth == 0,
            }
            false
        })
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    bare.split_whitespace().collect::<Vec<_>>().join(" ")
}
