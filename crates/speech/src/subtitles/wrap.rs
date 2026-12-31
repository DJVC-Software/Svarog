//! Repli du texte d'un segment en lignes de sous-titre.
//!
//! Les retours à la ligne du texte sont respectés d'abord ; chaque ligne
//! est ensuite repliée à [`MAX_LINE_CHARS`] caractères — des caractères
//! Unicode, pas des octets — sur les blancs, un seul espace entre deux mots.
//! Un mot plus long que la limite fait sa ligne entier. Une ligne sans mot
//! n'en fait aucune.

use super::MAX_LINE_CHARS;

/// Une ligne de sous-titre et le nombre de mots qu'elle porte : c'est lui
/// qui retrouve l'horodatage du premier mot d'un sous-titre.
pub(super) struct Line {
    pub(super) text: String,
    pub(super) words: usize,
}

/// Les lignes de `text`, dans l'ordre.
pub(super) fn lines(text: &str) -> Vec<Line> {
    text.lines().flat_map(wrap).collect()
}

fn wrap(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut current = Line {
        text: String::new(),
        words: 0,
    };
    let mut width = 0;
    for word in text.split_whitespace() {
        let word_width = word.chars().count();
        if current.words > 0 && width + 1 + word_width > MAX_LINE_CHARS {
            lines.push(std::mem::replace(
                &mut current,
                Line {
                    text: String::new(),
                    words: 0,
                },
            ));
            width = 0;
        }
        if current.words > 0 {
            current.text.push(' ');
            width += 1;
        }
        current.text.push_str(word);
        current.words += 1;
        width += word_width;
    }
    if current.words > 0 {
        lines.push(current);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(text: &str) -> Vec<(String, usize)> {
        lines(text)
            .into_iter()
            .map(|line| (line.text, line.words))
            .collect()
    }

    #[test]
    fn wrap_breaks_on_a_blank_before_the_limit() {
        let text = "Svarog est un moteur de montage vidéo piloté par un agent, qui transcrit.";
        assert_eq!(
            texts(text),
            [
                ("Svarog est un moteur de montage vidéo".to_owned(), 7),
                ("piloté par un agent, qui transcrit.".to_owned(), 6),
            ]
        );
    }

    #[test]
    fn wrap_fills_a_line_to_exactly_the_limit() {
        // 42 caractères, blancs compris.
        let text = "abcdefghij abcdefghij abcdefghij abcdefghi x";
        assert_eq!(
            texts(text),
            [
                ("abcdefghij abcdefghij abcdefghij abcdefghi".to_owned(), 4),
                ("x".to_owned(), 1),
            ]
        );
    }

    #[test]
    fn wrap_counts_characters_not_bytes() {
        // Vingt-neuf lettres cyrilliques, une virgule, quatre blancs :
        // 34 caractères, 63 octets. Une seule ligne.
        let text = "Добродошли у Сварог, мотор монтаже";
        assert_eq!(texts(text), [(text.to_owned(), 5)]);
    }

    #[test]
    fn wrap_keeps_a_word_longer_than_the_limit_whole() {
        let long = "https://example.org/une-adresse-qui-ne-se-coupe-pas";
        let text = format!("voir {long} ici");
        assert_eq!(
            texts(&text),
            [
                ("voir".to_owned(), 1),
                (long.to_owned(), 1),
                ("ici".to_owned(), 1),
            ]
        );
    }

    #[test]
    fn wrap_keeps_the_line_breaks_of_the_text_and_normalises_blanks() {
        assert_eq!(
            texts("Prva  linija,\r\ndruga\tlinija.\n\n"),
            [
                ("Prva linija,".to_owned(), 2),
                ("druga linija.".to_owned(), 2)
            ]
        );
    }

    #[test]
    fn a_text_without_words_makes_no_line() {
        assert!(lines("").is_empty());
        assert!(lines(" \n\t").is_empty());
    }
}
