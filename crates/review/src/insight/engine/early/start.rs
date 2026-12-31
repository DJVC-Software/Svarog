//! Repérer celui qui décolle (SV-459) : le **centile de trajectoire** d'un
//! post, le rang de ses vues parmi celles des posts d'avant de son compte
//! au même âge. Au-delà du 90e, il « démarre fort », si sa vitesse ne
//! retombe pas : un pic exogène décroît vite, une montée endogène tient
//! (Crane et Sornette, 2008). En deçà du 10e, il « démarre lentement ».

use super::super::stats::as_f64;
use super::backtest::Track;

const HOUR: i64 = 3_600;
/// Les posts du compte au même âge qu'il faut au moins pour un centile.
const PEERS: usize = 10;
/// Les bornes des deux pastilles.
const STRONG: f64 = 90.0;
const SLOW: f64 = 10.0;
/// La vitesse se lit sur les trois dernières heures, contre les trois
/// d'avant ; elle « ne retombe pas » si elle en garde 80 %.
const WINDOW: i64 = 3 * HOUR;
const HOLDS: f64 = 0.8;

/// Comment un post démarre face à son compte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    Strong,
    Slow,
}

impl Start {
    /// Le mot de la pastille.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Strong => "démarre fort",
            Self::Slow => "démarre lentement",
        }
    }
}

/// Le centile de `track` à `age` parmi les posts d'avant de son compte
/// qui ont traversé cet âge, et sa pastille ; rien sous [`PEERS`] posts.
pub(super) fn start(tracks: &[Track], track: &Track, age: i64) -> Option<(f64, Option<Start>)> {
    let own = track.path.level(age)?;
    let peers: Vec<f64> = tracks
        .iter()
        .filter(|peer| peer.account == track.account && peer.published < track.published)
        .filter_map(|peer| peer.path.level(age))
        .collect();
    if peers.len() < PEERS {
        return None;
    }
    let below = peers.iter().filter(|level| **level < own).count();
    let tied = peers
        .iter()
        .filter(|level| level.total_cmp(&own).is_eq())
        .count();
    let centile = 100.0 * (as_f64(below) + as_f64(tied) / 2.0) / as_f64(peers.len());
    // Jamais avant deux relevés.
    let (_, seen) = track.path.reach();
    let start = if seen < 2 {
        None
    } else if centile >= STRONG && holds(track, age) {
        Some(Start::Strong)
    } else if centile <= SLOW {
        Some(Start::Slow)
    } else {
        None
    };
    Some((centile, start))
}

/// Vrai si la vitesse des dernières heures de `track` à `age` garde au
/// moins [`HOLDS`] de celle d'avant ; la fenêtre se réduit à la moitié de
/// l'âge pour un post de moins de six heures.
fn holds(track: &Track, age: i64) -> bool {
    let window = WINDOW.min(age / 2);
    let views = |at: i64| track.path.views(at);
    let (Some(now), Some(middle), Some(before)) =
        (views(age), views(age - window), views(age - 2 * window))
    else {
        return false;
    };
    let (recent, earlier) = (now - middle, middle - before);
    if earlier <= 0.0 {
        return recent > 0.0;
    }
    recent / earlier >= HOLDS
}
