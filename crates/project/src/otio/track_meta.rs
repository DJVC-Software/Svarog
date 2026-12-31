//! Ce qu'OTIO ne porte pas d'une piste, gardé dans sa métadonnée : son
//! identité, sa nature, son verrou, son volume, son solo et son
//! panoramique (SV-413), son ducking (SV-414). La relecture (`read/track.rs`) remet les valeurs
//! par défaut à ce qui manque.

use serde::Serialize;
use svarog_timeline::{Duck, Pan, Track, TrackId, TrackKind, Volume};

/// Ce qu'OTIO ne porte pas d'une piste.
#[derive(Serialize)]
pub(super) struct TrackMeta {
    id: TrackId,
    kind: TrackKind,
    locked: bool,
    #[serde(skip_serializing_if = "Volume::is_unity")]
    volume: Volume,
    #[serde(skip_serializing_if = "is_false")]
    solo: bool,
    #[serde(skip_serializing_if = "Pan::is_center")]
    pan: Pan,
    #[serde(skip_serializing_if = "Option::is_none")]
    duck: Option<Duck>,
}

/// Vrai hors solo ; par référence, comme `serde` l'appelle.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "la signature que serde appelle"
)]
const fn is_false(on: &bool) -> bool {
    !*on
}

impl TrackMeta {
    /// Ce que `track` doit garder à travers OTIO.
    pub(super) const fn of(track: &Track) -> Self {
        Self {
            id: track.id(),
            kind: track.kind(),
            locked: track.locked,
            volume: track.volume,
            solo: track.solo,
            pan: track.pan,
            duck: track.duck,
        }
    }
}
