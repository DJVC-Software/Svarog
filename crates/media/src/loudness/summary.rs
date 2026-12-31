//! Le résumé qu'`ebur128` écrit dans stderr à la fin d'une mesure :
//!
//! ```text
//! [Parsed_ebur128_0 @ 0x…] Summary:
//!
//!   Integrated loudness:
//!     I:         -21.8 LUFS
//!   …
//!   Sample peak:
//!     Peak:      -18.1 dBFS
//! ```
//!
//! Le dernier `I:` et le dernier `Peak:` font foi : ce sont ceux du
//! résumé, après les éventuelles lignes de progression.

use super::Loudness;

/// La sonie que `stderr` résume ; `None` sans sonie intégrée lisible.
pub(super) fn read(stderr: &[u8]) -> Option<Loudness> {
    let text = String::from_utf8_lossy(stderr);
    let integrated = last_value(&text, "I:", "LUFS")?;
    let peak = last_value(&text, "Peak:", "dBFS");
    Some(Loudness {
        integrated: tenths(integrated)?,
        peak: peak.and_then(tenths),
    })
}

/// Le nombre de la dernière ligne qui commence par `label` et finit par
/// `unit`, tel qu'écrit.
fn last_value<'a>(text: &'a str, label: &str, unit: &str) -> Option<&'a str> {
    text.lines().rev().find_map(|line| {
        let rest = line.trim().strip_prefix(label)?;
        rest.trim().strip_suffix(unit).map(str::trim)
    })
}

/// `-21.8` en dixièmes, `-218` ; `None` pour `-inf` ou un nombre mal
/// écrit.
pub(super) fn tenths(written: &str) -> Option<i32> {
    let (negative, digits) = match written.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, written),
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    let whole: i32 = whole.parse().ok()?;
    let tenth: i32 = fraction.chars().next()?.to_digit(10)?.try_into().ok()?;
    let value = whole.checked_mul(10)?.checked_add(tenth)?;
    Some(if negative { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMMARY: &str = "[Parsed_ebur128_0 @ 0x1] Summary:\n\n  Integrated loudness:\n    \
        I:         -21.8 LUFS\n    Threshold: -31.8 LUFS\n\n  Sample peak:\n    Peak:      -18.1 dBFS\n";

    #[test]
    fn the_summary_reads_in_tenths() {
        let read = read(SUMMARY.as_bytes());
        assert_eq!(
            read,
            Some(Loudness {
                integrated: -218,
                peak: Some(-181)
            })
        );
    }

    #[test]
    fn a_silence_has_no_peak_and_a_missing_summary_reads_nothing() {
        let silent = SUMMARY
            .replace("-18.1 dBFS", "-inf dBFS")
            .replace("-21.8", "-70.0");
        assert_eq!(
            read(silent.as_bytes()),
            Some(Loudness {
                integrated: -700,
                peak: None
            })
        );
        assert_eq!(read(b"rien"), None);
    }
}
