//! Ce qu'on garde de stderr quand un processus échoue : ffmpeg et ffprobe
//! écrivent la cause en dernier (`moov atom not found`, `Invalid data
//! found…`). L'erreur du domaine en garde les derniers octets ; le journal
//! en garde les dernières lignes, plus, jamais tout — stderr capturé fait
//! jusqu'à un mébioctet, et un `-v verbose` en remplit vite.

/// Octets gardés dans [`crate::Error::Unreadable`].
const ERROR_TAIL: usize = 200;

/// Lignes gardées dans l'avertissement du journal.
const WARN_LINES: usize = 50;

/// Octets au plus dans cet avertissement : cinquante lignes de ffmpeg
/// tiennent dedans, une ligne interminable n'y entre pas entière.
const WARN_BYTES: usize = 4096;

/// Les derniers octets, pour l'erreur.
pub(super) fn tail(stderr: &[u8]) -> String {
    last_bytes(stderr, ERROR_TAIL).trim().to_owned()
}

/// Les dernières lignes, pour le journal, bornées en octets.
pub(super) fn last_lines(stderr: &[u8]) -> String {
    let text = last_bytes(stderr, WARN_BYTES);
    let skipped = text.lines().count().saturating_sub(WARN_LINES);
    text.lines()
        .skip(skipped)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

// Jamais coupé au milieu d'un caractère : le début est avancé jusqu'à la
// prochaine frontière.
fn last_bytes(stderr: &[u8], limit: usize) -> String {
    let text = String::from_utf8_lossy(stderr);
    let mut start = text.len().saturating_sub(limit);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tail_keeps_the_last_bytes_on_a_character_boundary() {
        assert_eq!(tail(b"  moov atom not found\n"), "moov atom not found");
        // « é » (2 octets) puis 199 « a » : les 200 derniers octets
        // commenceraient au milieu de « é », le début avance d'un octet.
        let long = format!("é{}", "a".repeat(199));
        assert_eq!(tail(long.as_bytes()), "a".repeat(199));
        assert_eq!(tail(b""), "");
    }

    #[test]
    fn the_last_lines_keep_fifty_lines_at_most() {
        let lines: Vec<String> = (1..=60).map(|n| format!("ligne {n}")).collect();
        let text = lines.join("\n") + "\n";
        let kept = last_lines(text.as_bytes());
        assert!(kept.starts_with("ligne 11\n"), "{kept}");
        assert!(kept.ends_with("ligne 60"), "{kept}");
        assert_eq!(kept.lines().count(), 50);
        assert_eq!(last_lines(b"une seule\n"), "une seule");
    }

    #[test]
    fn the_last_lines_never_exceed_the_byte_bound() {
        let huge = "x".repeat(10_000);
        let kept = last_lines(huge.as_bytes());
        assert_eq!(kept.len(), 4096);
    }
}
