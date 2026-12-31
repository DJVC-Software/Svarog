//! Les règles d'indices du catalogue (SV-438) : deviner, en dernier
//! recours, l'étiquette d'un post — ou d'un brouillon (SV-480) — d'après
//! ses mots, sa ponctuation, ses chiffres et ses emojis. Le catalogue
//! lui-même vit avec Diffusion ; ses indices sont des données, que la
//! fenêtre lit dans ses fichiers et le serveur dans le fichier de
//! prévision.
//!
//! **Un mot se cherche entier** : « top » ne se trouve pas dans « stop ».
//! Une expression faite de lettres se cherche entre des frontières de
//! mots ; une autre (« % », « 1v », un emoji) se cherche telle quelle.

use serde::{Deserialize, Serialize};

/// Les points à partir desquels une entrée est devinée.
const ENOUGH: u32 = 2;
/// L'ouverture d'un texte, en caractères : sa première ligne, au plus.
const FIRST_LINE: usize = 140;

/// Les indices de repérage d'une entrée du catalogue.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cues {
    /// Des mots ou expressions ; chacun trouvé vaut un point, trois au
    /// plus.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    /// Le texte commence par l'un d'eux : deux points.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub starts: Vec<String>,
    /// Le texte pose une question : un point.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub question: bool,
    /// Le texte porte un chiffre : un point.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub number: bool,
    /// L'un d'eux est présent : un point.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub emojis: Vec<String>,
}

/// Un texte prêt à être fouillé.
#[derive(Clone, Debug)]
pub struct Haystack {
    /// En minuscules.
    lower: String,
    /// En minuscules, chaque signe qui n'est ni lettre ni chiffre
    /// remplacé par une espace, entouré d'espaces.
    words: String,
}

impl Haystack {
    /// Le texte `text`.
    #[must_use]
    pub fn new(text: &str) -> Self {
        let lower = text.to_lowercase();
        let spaced: String = lower
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '\'' || c == '’' {
                    c
                } else {
                    ' '
                }
            })
            .collect();
        let words = format!(
            " {} ",
            spaced.split_whitespace().collect::<Vec<_>>().join(" ")
        );
        Self { lower, words }
    }

    /// Où se cherche l'accroche : le texte des trois premières secondes
    /// de la vidéo `opening`, puis la première ligne non vide de la
    /// légende `caption`.
    #[must_use]
    pub fn opening(opening: &str, caption: &str) -> Self {
        let first = caption.lines().find(|line| !line.trim().is_empty());
        let first: String = first.unwrap_or_default().chars().take(FIRST_LINE).collect();
        Self::new(&format!("{opening} {first}"))
    }

    /// Vrai si `needle` y est, entier quand il est fait de lettres.
    fn has(&self, needle: &str) -> bool {
        let needle = needle.to_lowercase();
        let wordy = needle
            .chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '\'' || c == '’' || c == '-');
        if wordy && !needle.trim().is_empty() {
            let spaced = needle.replace('-', " ");
            self.words.contains(&format!(" {} ", spaced.trim()))
        } else {
            self.lower.contains(needle.trim())
        }
    }

    /// Vrai s'il commence par `needle`, entier.
    fn starts(&self, needle: &str) -> bool {
        let needle = needle.to_lowercase();
        let rest = self.lower.trim_start().strip_prefix(needle.trim());
        rest.is_some_and(|rest| {
            rest.chars()
                .next()
                .is_none_or(|next| !next.is_alphanumeric())
        })
    }

    /// Le nombre de `words` qui s'y trouvent.
    #[must_use]
    pub fn count(&self, words: &[String]) -> usize {
        words.iter().filter(|word| self.has(word)).count()
    }

    /// Les points que `cues` marquent sur ce texte.
    #[must_use]
    pub fn score(&self, cues: &Cues) -> u32 {
        let count = |found: usize| u32::try_from(found).unwrap_or(u32::MAX);
        let words = count(self.count(&cues.words));
        let starts = if cues.starts.iter().any(|start| self.starts(start)) {
            2
        } else {
            0
        };
        let question = u32::from(cues.question && self.lower.contains('?'));
        let number = u32::from(cues.number && self.lower.chars().any(|c| c.is_ascii_digit()));
        let emoji = u32::from(
            cues.emojis
                .iter()
                .any(|emoji| self.lower.contains(emoji.as_str())),
        );
        words.min(3) + starts + question + number + emoji
    }
}

/// L'entrée de `entries`, chacune avec ses indices, que `text` désigne
/// le mieux, si elle marque assez de points ; la première l'emporte à
/// égalité.
#[must_use]
pub fn guess_by_cues<'a, T>(entries: &[(&'a T, &Cues)], text: &Haystack) -> Option<&'a T> {
    let mut best: Option<(&T, u32)> = None;
    for (entry, cues) in entries {
        let points = text.score(cues);
        if points >= ENOUGH && best.is_none_or(|(_, top)| points > top) {
            best = Some((*entry, points));
        }
    }
    best.map(|(entry, _)| entry)
}
