//! L'échappement d'un `filter_complex`, en deux niveaux, d'après
//! ffmpeg-filters « Notes on filtergraph escaping » et ffmpeg-utils
//! « Quoting and escaping ».
//!
//! ffmpeg lit un graphe avec un seul lecteur, `av_get_token`, appliqué
//! deux fois : d'abord au texte du graphe, pour en couper les nœuds et les
//! étiquettes, puis à la chaîne d'arguments de chaque nœud, pour en couper
//! les options. Chaque passage retire un niveau d'échappement : `\` protège
//! le caractère qui le suit, `'…'` cite tel quel, et les blancs de tête et
//! de queue d'un jeton sont ôtés sauf s'ils sont protégés. Une valeur
//! d'option s'échappe donc deux fois, dans cet ordre :
//!
//! 1. **La valeur d'option** ([`option_value`]) : `:` sépare les options,
//!    `\` et `'` sont les caractères d'échappement ; les trois se
//!    protègent.
//! 2. **Le texte du graphe** ([`graph_text`]) : `[` `]` `,` `;` découpent
//!    le graphe, `\` et `'` s'échappent encore — ceux du niveau 1 compris.
//!
//! L'exemple de la documentation, vérifié sur ffmpeg 9 :
//!
//! ```text
//! this is a 'string': may contain one, or more, special characters
//! niveau 1 : this is a \'string\'\: may contain one, or more, special characters
//! niveau 2 : this is a \\\'string\\\'\\: may contain one\, or more\, special characters
//! ```
//!
//! Aucun troisième niveau : le graphe part dans un tableau d'arguments,
//! jamais par un shell (docs/INGENIERIE.md § 2.5). Le `%` n'est spécial à
//! aucun des deux : c'est `drawtext` qui, à l'expansion de `text=`, y lit
//! une fonction `%{…}` et refuse un `%` seul (« Stray % »). Le calque
//! texte (SV-076) lui retire cette lecture plutôt que d'ajouter un
//! niveau pour lui : il pose `expansion=none`, et son texte traverse les
//! deux niveaux comme n'importe quelle autre valeur d'option.
//!
//! Les blancs de bord (` `, `\t`, `\n`, `\r`) se protègent aux deux
//! niveaux : un `text=` qui finit par une espace la perdrait au premier
//! passage, puisque `\ ` du niveau 1 devient `\\` puis une espace nue au
//! niveau 2 ; il faut donc `\\\ `.

/// Le niveau 1 : la valeur d'une option, telle que le filtre la lira.
pub(super) fn option_value(text: &str) -> String {
    escape(text, &[':'])
}

/// Le niveau 2 : un texte inséré dans le graphe, tel que le lecteur du
/// graphe le rendra au filtre.
pub(super) fn graph_text(text: &str) -> String {
    escape(text, &['[', ']', ',', ';'])
}

/// Les blancs que `av_get_token` ôte aux bords d'un jeton
/// (`WHITESPACES` de libavutil).
const EDGE_BLANKS: [char; 4] = [' ', '\t', '\n', '\r'];

/// Protège par `\` les caractères d'échappement, `specials`, et les blancs
/// de tête et de queue.
fn escape(text: &str, specials: &[char]) -> String {
    let head = text.len() - text.trim_start_matches(EDGE_BLANKS).len();
    let tail = text.trim_end_matches(EDGE_BLANKS).len();
    let mut out = String::with_capacity(text.len() * 2);
    for (index, c) in text.char_indices() {
        let at_edge = index < head || index >= tail;
        if at_edge || c == '\\' || c == '\'' || specials.contains(&c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC_TEXT: &str = "this is a 'string': may contain one, or more, special characters";

    #[test]
    fn the_first_level_protects_the_colon_and_the_escaping_characters() {
        assert_eq!(
            option_value(DOC_TEXT),
            r"this is a \'string\'\: may contain one, or more, special characters"
        );
    }

    #[test]
    fn the_second_level_protects_the_graph_separators_and_doubles_the_first() {
        assert_eq!(
            graph_text(&option_value(DOC_TEXT)),
            r"this is a \\\'string\\\'\\: may contain one\, or more\, special characters"
        );
    }

    #[test]
    fn a_text_with_every_special_character_and_a_percent_gives_the_documented_form() {
        // `%` n'est pas au graphe : il passe tel quel, `drawtext` en décide.
        let text = r"it's 50% off: a\b, [c];d";
        assert_eq!(
            graph_text(&option_value(text)),
            r"it\\\'s 50% off\\: a\\\\b\, \[c\]\;d"
        );
    }

    #[test]
    fn edge_blanks_are_protected_at_both_levels_and_inner_ones_are_not() {
        assert_eq!(option_value(" 50 off\t"), "\\ 50 off\\\t");
        assert_eq!(graph_text(&option_value(" 50 off ")), r"\\ 50 off\\\ ");
        assert_eq!(option_value("   "), r"\ \ \ ");
    }

    #[test]
    fn a_windows_font_path_keeps_its_drive_and_separators() {
        assert_eq!(
            graph_text(&option_value(r"C:\Windows\Fonts\arial.ttf")),
            r"C\\:\\\\Windows\\\\Fonts\\\\arial.ttf"
        );
    }

    #[test]
    fn a_plain_value_is_left_alone() {
        assert_eq!(option_value("1920"), "1920");
        assert_eq!(graph_text("between(t,1,2)"), r"between(t\,1\,2)");
        assert_eq!(graph_text(""), "");
    }
}
