//! Le rôle d'une piste au mix : voix, musique ou bruitages.
//!
//! **Le ducking parle d'abord** (SV-414) : la piste qui baisse est une
//! musique, celle sous laquelle elle baisse est une voix, quel que soit
//! leur nom. Sinon, le début du nom, sans casse : `voix`, `voice`,
//! `dialogue`, `narration` ; `musique`, `music` ; `bruitage`, `sfx`,
//! `effets`, `foley`. Ce sont les noms que la fenêtre propose et que la
//! recette MCP écrit (`docs/mcp/montage.md`). Une piste qui n'est que du
//! son sans rôle n'est pas contrôlée.
//!
//! **Une piste guide n'a pas de rôle** (SV-485) : elle ne part pas au
//! rendu, et le mix qu'on contrôle est celui qui part.

use crate::timeline::Timeline;
use crate::track::{Track, TrackKind};

/// Les débuts de nom d'une voix.
const VOICE: [&str; 4] = ["voix", "voice", "dialogue", "narration"];
/// Les débuts de nom d'une musique.
const MUSIC: [&str; 2] = ["musique", "music"];
/// Les débuts de nom d'une piste de bruitages.
const EFFECTS: [&str; 4] = ["bruitage", "sfx", "effets", "foley"];

/// Le rôle d'une piste de son au mix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// Les répliques.
    Voice,
    /// La musique, qui baisse sous la voix.
    Music,
    /// Les bruitages, chacun calé sur son marqueur.
    Effects,
}

impl Role {
    /// Le rôle de `track` dans `timeline` ; `None` pour une piste qui
    /// n'est pas de son, pour une piste guide, ou dont rien ne dit le
    /// rôle.
    #[must_use]
    pub fn of(timeline: &Timeline, track: &Track) -> Option<Self> {
        if track.kind() != TrackKind::Audio || track.guide {
            return None;
        }
        if track.duck.is_some() {
            return Some(Self::Music);
        }
        let ducked_under = |other: &Track| other.duck.is_some_and(|duck| duck.under == track.id());
        if timeline.tracks().iter().any(ducked_under) {
            return Some(Self::Voice);
        }
        let name = track.name.trim().to_lowercase();
        let named = |prefixes: &[&str]| prefixes.iter().any(|prefix| name.starts_with(prefix));
        [(Self::Voice, &VOICE[..]), (Self::Music, &MUSIC[..])]
            .into_iter()
            .chain([(Self::Effects, &EFFECTS[..])])
            .find_map(|(role, prefixes)| named(prefixes).then_some(role))
    }
}
