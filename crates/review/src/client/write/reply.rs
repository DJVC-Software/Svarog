//! Ce que `timeline_edit` rend à la fenêtre : le rang de l'historique, et
//! ce qu'un suivi du sujet a posé (SV-502, `followed` de SV-487).

use serde::Deserialize;
use svarog_timeline::{TimeRange, Timecode};

use crate::domain::{Followed, ItemId};

/// La réponse de `timeline_edit`.
#[derive(Deserialize)]
pub(in crate::client) struct Edited {
    /// Combien d'opérations restent à défaire : nul, rien n'est écrit.
    pub(in crate::client) history_position: u64,
    /// Un objet par clip suivi, absent hors d'un suivi.
    #[serde(default)]
    followed: Vec<Posed>,
}

/// Ce qu'un suivi a posé sur un clip, tel que le serveur l'écrit.
#[derive(Deserialize)]
struct Posed {
    clip_id: String,
    scale: Option<i32>,
    keys: Keys,
    #[serde(default)]
    outside_zone: Vec<Outside>,
}

/// Les images clés posées, membre par membre.
#[derive(Deserialize)]
struct Keys {
    x: usize,
    y: usize,
    scale: usize,
}

/// Un intervalle où le sujet sort de sa zone, ses bornes dans l'écriture
/// compacte du serveur : `"4.5"`, ou `"1/24"` quand le décimal ne tombe
/// pas juste.
#[derive(Deserialize)]
struct Outside {
    start: String,
    end: String,
}

impl Edited {
    /// La réponse d'une écriture d'un outil qui ne rend pas de rang, la
    /// recette d'un média généré (SV-513) : tenue pour écrite.
    pub(in crate::client) const fn written() -> Self {
        Self {
            history_position: 1,
            followed: Vec::new(),
        }
    }

    /// Ce que le suivi a posé sur le premier clip suivi, le seul que la
    /// fenêtre demande ; `None` hors d'un suivi, ou sur un intervalle qui
    /// ne se lit pas.
    pub(in crate::client) fn followed(self) -> Option<Followed> {
        let posed = self.followed.into_iter().next()?;
        let outside = posed.outside_zone.iter().map(|span| {
            let (start, end) = (compact(&span.start)?, compact(&span.end)?);
            TimeRange::new(start, end.checked_sub(start).ok()?).ok()
        });
        Some(Followed {
            clip: ItemId(posed.clip_id),
            scale: posed.scale,
            keys: [posed.keys.x, posed.keys.y, posed.keys.scale],
            outside: outside.collect::<Option<_>>()?,
        })
    }
}

/// Le temps qu'écrit `text`, en `num/den` ou en décimal au point.
fn compact(text: &str) -> Option<Timecode> {
    if let Some((num, den)) = text.split_once('/') {
        return Timecode::new(num.parse().ok()?, den.parse().ok()?).ok();
    }
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let places = u32::try_from(fraction.len())
        .ok()
        .filter(|places| *places <= 9)?;
    let den = 10_u32.pow(places);
    let negative = whole.starts_with('-');
    let whole: i64 = whole.trim_start_matches('-').parse().ok()?;
    let fraction: i64 = if fraction.is_empty() {
        0
    } else {
        fraction.parse().ok()?
    };
    let num = whole.checked_mul(i64::from(den))?.checked_add(fraction)?;
    Timecode::new(if negative { -num } else { num }, den).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_compact_time_is_read_in_decimal_or_as_a_fraction() -> TestResult {
        assert_eq!(compact("4.5"), Some(Timecode::new(9, 2)?));
        assert_eq!(compact("12"), Some(Timecode::new(12, 1)?));
        assert_eq!(compact("1/24"), Some(Timecode::new(1, 24)?));
        assert_eq!(compact("demain"), None);
        Ok(())
    }
}
