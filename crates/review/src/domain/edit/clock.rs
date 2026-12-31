//! Un instant tapé dans l'inspecteur (SV-351), dans la forme où la fenêtre
//! l'affiche : `HH:MM:SS.mmm`, que `Display` de `Timecode` écrit, lu comme
//! le rationnel exact `millièmes/1000`, sans flottant.
//!
//! **La forme que le champ montre, et elle seule.** Le serveur lit aussi
//! `"num/den"` (ADR 0007) ; la fenêtre ne l'affiche nulle part, et un champ
//! n'a pas à lire ce qu'il ne montre pas. Deux chiffres au moins pour les
//! heures, deux pour les minutes et les secondes, trois pour les
//! millièmes : soixante minutes ou soixante secondes seraient une seconde
//! écriture du même instant, que `Display` n'écrit jamais, et le serveur
//! les refuse aussi (`tools/time.rs` de `svarog-mcp`).

use svarog_timeline::Timecode;

/// Millièmes d'une seconde : la base où `HH:MM:SS.mmm` se lit.
const THOUSAND: u32 = 1_000;

/// L'instant qu'écrit `text`, blancs de bord ôtés ; `None` s'il n'est pas
/// de la forme `HH:MM:SS.mmm`, signe compris, ou ne s'écrit pas en
/// instant.
pub(in crate::domain) fn read(text: &str) -> Option<Timecode> {
    let text = text.trim();
    let (sign, unsigned) = text.strip_prefix('-').map_or((1, text), |rest| (-1, rest));
    let (hours, rest) = unsigned.split_once(':')?;
    let (minutes, rest) = rest.split_once(':')?;
    let (seconds, thousandths) = rest.split_once('.')?;
    let total = number(hours, 2..=usize::MAX, i64::MAX)?
        .checked_mul(3_600_000)?
        .checked_add(number(minutes, 2..=2, 59)? * 60_000)?
        .checked_add(number(seconds, 2..=2, 59)? * 1_000)?
        .checked_add(number(thousandths, 3..=3, 999)?)?;
    Timecode::new(sign * total, THOUSAND).ok()
}

/// La valeur de `text`, chiffres ASCII seuls, d'un nombre de chiffres dans
/// `width`, au plus `most`.
fn number(text: &str, width: std::ops::RangeInclusive<usize>, most: i64) -> Option<i64> {
    let digits = text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits || !width.contains(&text.len()) {
        return None;
    }
    text.parse().ok().filter(|value| *value <= most)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::Timecode;

    use super::read;

    /// Ce que `Display` écrit se relit à l'identique, signe compris, et les
    /// blancs de bord ne comptent pas.
    ///
    /// La mutation qu'il tue : les millièmes lus comme des centièmes, où
    /// `00:01:02.500` vaudrait 67 s.
    #[test]
    fn what_the_window_shows_reads_back_exactly() -> Result<(), Box<dyn StdError>> {
        for (text, num, den) in [
            ("00:00:02.000", 2, 1),
            ("00:01:02.500", 125, 2),
            (" 01:00:00.041 ", 3_600_041, 1_000),
            ("-00:00:00.333", -333, 1_000),
            ("100:00:00.000", 360_000, 1),
        ] {
            assert_eq!(read(text), Some(Timecode::new(num, den)?), "{text}");
        }
        Ok(())
    }

    /// Ni un décimal, ni des secondes nues, ni un compteur de trames, ni
    /// soixante minutes, ni un chiffre de moins : rien que la forme montrée.
    ///
    /// La mutation qu'elle tue : la largeur des minutes jamais jugée, où
    /// `00:1:02.500` se lirait.
    #[test]
    fn any_other_writing_reads_nothing() {
        for text in [
            "2.5",
            "2",
            "2/1",
            "00:00:02:12",
            "00:60:00.000",
            "00:1:02.500",
            "0:00:02.000",
            "00:00:02.5",
            "00:00:02.+50",
            "",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
