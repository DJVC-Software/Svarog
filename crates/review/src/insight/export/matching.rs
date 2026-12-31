//! Le post d'une ligne d'export (SV-440) : par son lien, sinon par
//! l'identifiant que le réseau lui donne et que le lien du post porte,
//! sinon par sa date et son titre. Le doute ne relie pas : deux posts qui
//! conviennent laissent la ligne sans post, et elle est dite.

use super::lines::Line;
use super::reading::fold;

/// L'écart toléré entre la date d'un export et l'instant du post : un
/// export date au jour, dans le fuseau du compte, qu'il ne dit pas.
const SLACK: i64 = 36 * 3_600;
/// Les caractères de titre comparés, au plus, et au moins.
const TITLE: usize = 40;
const TITLE_MIN: usize = 8;
/// La longueur sous laquelle un identifiant ne se cherche pas dans un
/// lien : trop court, il s'y trouverait par hasard.
const ID_MIN: usize = 5;

/// Un post connu, tel que le rapprochement le lit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Known<'a> {
    pub key: &'a str,
    /// Le réseau, tel que Buffer le nomme.
    pub network: &'a str,
    pub at: i64,
    pub link: &'a str,
    pub text: &'a str,
}

/// Ce que le rapprochement d'une ligne a donné.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Found<'a> {
    Post(&'a str),
    None,
    Several,
}

/// Le post de `line` parmi `known`, du réseau `network` s'il est connu.
pub(super) fn find<'a>(line: &Line, known: &[Known<'a>], network: Option<&str>) -> Found<'a> {
    let posts: Vec<&Known<'a>> = known
        .iter()
        .filter(|post| network.is_none_or(|network| post.network == network))
        .collect();
    let address = bare(&line.link);
    let id = line.id.trim();
    let tries: [&dyn Fn(&Known<'_>) -> bool; 3] = [
        &|post| !address.is_empty() && bare(post.link) == address,
        &|post| id.chars().count() >= ID_MIN && carries(post.link, id),
        &|post| near(&line.at, post.at) && same_title(&line.title, post.text),
    ];
    for test in tries {
        let found: Vec<&str> = posts
            .iter()
            .filter(|post| test(post))
            .map(|p| p.key)
            .collect();
        match found.as_slice() {
            [] => {}
            [key] => return Found::Post(key),
            _ => return Found::Several,
        }
    }
    Found::None
}

/// Un lien sans ce qui ne dit pas le post : protocole, `www.` ou `m.`,
/// paramètres de suivi, barre finale ; `?v=` de `YouTube` gardé.
fn bare(link: &str) -> String {
    let link = fold(link.trim());
    let link = link
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.")
        .trim_start_matches("m.");
    let (path, query) = link.split_once('?').unwrap_or((link, ""));
    let video = query.split('&').find(|part| part.starts_with("v="));
    let mut kept = path.trim_end_matches('/').to_owned();
    if let Some(video) = video {
        kept.push('?');
        kept.push_str(video);
    }
    kept
}

/// Vrai si le lien `link` porte l'identifiant `id` entre deux
/// séparateurs : `…/shorts/ID`, `…/video/ID`, `…?v=ID`.
fn carries(link: &str, id: &str) -> bool {
    link.split(['/', '?', '&', '=', '#']).any(|part| part == id)
}

/// Vrai si l'un des instants `dates` tombe près de `at`.
fn near(dates: &[i64], at: i64) -> bool {
    dates.iter().any(|date| (date - at).abs() <= SLACK)
}

/// Vrai si le titre d'un export et le texte d'un post commencent de même,
/// ou si le texte contient le titre : un titre de `YouTube` reprend le début
/// du texte, une légende de `TikTok` le texte entier.
fn same_title(title: &str, text: &str) -> bool {
    let (title, text) = (words(title), words(text));
    let shorter = title.chars().count().min(text.chars().count()).min(TITLE);
    if shorter < TITLE_MIN {
        return false;
    }
    let start = |s: &str| s.chars().take(shorter).collect::<String>();
    start(&title) == start(&text) || text.contains(&title)
}

/// Les mots de `text`, repliés, séparés d'une espace : la ponctuation et
/// les émojis ne distinguent pas deux titres.
fn words(text: &str) -> String {
    let folded: String = fold(text)
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '#' {
                c
            } else {
                ' '
            }
        })
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}
