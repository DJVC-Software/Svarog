//! Ce qu'on garde du stderr de ffmpeg pour le journal : ses dernières
//! lignes de prose, celles où il écrit la cause d'un échec.
//!
//! La progression arrive sur le même flux (`-progress pipe:2`) : sans
//! tri, cinquante lignes ne seraient que quatre blocs de `clé=valeur` et
//! la cause serait sortie de la fenêtre. Une ligne de bloc se reconnaît à
//! sa clé — minuscules, chiffres et soulignés, `frame`, `out_time_us`,
//! `stream_0_0_q` — là où les messages de ffmpeg sont de la prose
//! (« Error opening output file… »). Le tri porte sur la forme, pas sur
//! la liste des clés que `progress/block.rs` lit : une clé de plus dans
//! une version de ffmpeg ne ferait pas rentrer du bruit.
//!
//! La fenêtre est bornée en lignes et chaque ligne en octets : un rendu
//! long écrit des milliers de blocs, et une seule ligne interminable ne
//! doit pas tenir le journal à elle seule.

use std::collections::VecDeque;

/// Lignes gardées, comme `media` en garde pour ses processus.
const LINES: usize = 50;

/// Octets gardés par ligne : au-delà, la ligne est coupée.
const LINE_BYTES: usize = 400;

/// Les dernières lignes de prose d'un flux lu par morceaux.
#[derive(Debug, Default)]
pub(super) struct Tail {
    /// La ligne coupée par le dernier morceau, en attente de sa fin.
    pending: Vec<u8>,
    lines: VecDeque<String>,
}

impl Tail {
    /// Lit `bytes`, la suite du flux.
    pub(super) fn push(&mut self, bytes: &[u8]) {
        self.pending.extend_from_slice(bytes);
        while let Some(at) = self.pending.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=at).collect();
            self.keep(&line);
        }
        // Une ligne sans fin de ligne ne doit pas faire grossir le tampon
        // sans borne : ffmpeg écrit parfois sa progression sans retour.
        if self.pending.len() > LINE_BYTES {
            let extra = self.pending.len() - LINE_BYTES;
            self.pending.drain(..extra);
        }
    }

    /// Les dernières lignes gardées, une par ligne.
    pub(super) fn last_lines(&self) -> String {
        self.lines
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn keep(&mut self, line: &[u8]) {
        let text = String::from_utf8_lossy(line);
        let text = text.trim();
        if text.is_empty() || is_progress_field(text) {
            return;
        }
        if self.lines.len() == LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(truncated(text));
    }
}

/// Une ligne de bloc `-progress` : une clé de minuscules, de chiffres et
/// de soulignés, puis `=`.
fn is_progress_field(line: &str) -> bool {
    line.split_once('=').is_some_and(|(key, _)| {
        !key.is_empty()
            && key
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    })
}

/// La ligne, coupée à [`LINE_BYTES`] sur une frontière de caractère.
fn truncated(line: &str) -> String {
    if line.len() <= LINE_BYTES {
        return line.to_owned();
    }
    let mut end = LINE_BYTES;
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    line[..end].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les lignes gardées après avoir lu `chunks` dans l'ordre.
    fn fed(chunks: &[&str]) -> String {
        let mut tail = Tail::default();
        for chunk in chunks {
            tail.push(chunk.as_bytes());
        }
        tail.last_lines()
    }

    #[test]
    fn the_progress_blocks_are_dropped_and_the_messages_are_kept() {
        let stream = concat!(
            "frame=39\nfps=36.76\nstream_0_0_q=-0.0\nout_time_us=1718277\n",
            "speed=1.62x\nprogress=continue\n",
            "[out#0/mp4 @ 000001] Error opening output file final.mp4.\n",
            "Conversion failed!\n"
        );
        assert_eq!(
            fed(&[stream]),
            "[out#0/mp4 @ 000001] Error opening output file final.mp4.\nConversion failed!"
        );
    }

    #[test]
    fn a_line_cut_between_two_chunks_is_read_whole() {
        assert_eq!(fed(&["Conversion ", "failed!\n"]), "Conversion failed!");
        assert_eq!(
            fed(&["Unknown encoder 'libx", "264'\n"]),
            "Unknown encoder 'libx264'"
        );
    }

    #[test]
    fn a_line_without_its_newline_is_not_kept_yet() {
        assert_eq!(fed(&["Conversion failed!"]), "");
    }

    #[test]
    fn only_the_last_fifty_lines_are_kept() {
        let lines: Vec<String> = (1..=60).map(|n| format!("ligne {n}")).collect();
        let written = lines.join("\n") + "\n";
        let kept = fed(&[&written]);
        assert_eq!(kept.lines().count(), 50);
        assert!(kept.starts_with("ligne 11\n"), "{kept}");
        assert!(kept.ends_with("ligne 60"), "{kept}");
    }

    #[test]
    fn a_line_longer_than_the_bound_is_cut_on_a_character_boundary() {
        // Des caractères de trois octets, et la borne n'est pas nommée :
        // l'asserter contre la constante que `truncated` lit ne garderait
        // rien. Ce qui se vérifie est que la ligne a bien été coupée, et
        // que ce qui reste est un préfixe exact de ce qui a été lu — une
        // coupe à l'octet tomberait au milieu d'un caractère, qu'aucune
        // borne de trois ne divise.
        let line = "€".repeat(1_000);
        let kept = fed(&[&format!("{line}\n")]);
        assert!(
            kept.len() < line.len(),
            "la ligne n'a pas été coupée : {} octets",
            kept.len()
        );
        assert!(!kept.is_empty(), "toute la ligne a disparu");
        assert!(
            line.starts_with(kept.as_str()),
            "la coupe n'est pas un préfixe de la ligne : {kept}"
        );
    }

    #[test]
    fn a_message_that_carries_an_equals_sign_is_not_taken_for_progress() {
        assert!(!is_progress_field("Error setting option preset=bogus"));
        assert!(!is_progress_field("[AVFilterGraph] No such filter: 'nope'"));
        assert!(is_progress_field("out_time_ms=1718277"));
        assert!(is_progress_field("progress=end"));
        assert!(!is_progress_field("=42"), "une clé vide n'est pas une clé");
    }
}
