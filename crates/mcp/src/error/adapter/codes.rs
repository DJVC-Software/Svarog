//! Tous les codes de l'adaptateur en une liste, hors d'`adapter.rs`
//! qui passerait 300 lignes : seul le garde-fou la lit (`tests.rs`).

#[allow(
    clippy::wildcard_imports,
    reason = "la liste nomme chaque code du module"
)]
use super::*;

/// Tous les codes de l'adaptateur, dans l'ordre où ils sont écrits.
///
/// Le garde-fou est son seul lecteur : les outils nomment la constante
/// qu'ils refusent, pas la liste.
#[cfg(test)]
pub(crate) const CODES: [&str; 56] = [
    INVALID_PARAMS,
    INVALID_ID,
    INVALID_FRAME_RATE,
    INVALID_TIME,
    INVALID_SPEED,
    INVALID_VOLUME,
    INVALID_CURSOR,
    INVALID_LIMIT,
    EXCLUSIVE_PARAMS,
    RESPONSE_TOO_LARGE,
    THUMBNAIL_UNREADABLE,
    UNKNOWN_RENDER,
    NO_FFMPEG,
    PATH_OUTSIDE_ROOTS,
    TOO_MANY_STEPS,
    INVALID_LANGUAGE,
    MISSING_SOURCE,
    MISSING_STYLE,
    UNKNOWN_SUBTITLES,
    SUBTITLES_TOO_LARGE,
    UNREADABLE_SUBTITLES,
    INVALID_POSITION,
    EMPTY_UPDATE,
    NO_SYNTHESIZER,
    OFFLINE,
    NO_TRANSCRIBER,
    PROJECT_CHANGED,
    STALE_CLIP,
    INSTANT_OUTSIDE_MEDIA,
    IMAGE_UNWRITABLE,
    BATCH_FAILED,
    BATCH_TOO_LARGE,
    NESTED_BATCH,
    MISSING_TRACK,
    MISSING_MEDIA,
    UNKNOWN_SFX,
    UNKNOWN_TRANSITION_SHAPE,
    SFX_UNAVAILABLE,
    NO_GENERATOR,
    PROVIDER_UNPLUGGED,
    PROVIDER_UNCONFIRMED,
    EXAMPLE_UNSUPPORTED,
    GENERATION_FAILED,
    UNKNOWN_MUTE_TRACK,
    INVALID_VARIANT,
    TIMEOUT,
    UNKNOWN_TITLE_PRESET,
    INVALID_TRACK_FILE,
    TRACK_OUT_OF_BOUNDS,
    NO_TRACKED_SUBJECT,
    GENERATOR_UNAVAILABLE,
    NOT_GENERATED,
    STABILIZATION_PENDING,
    STABILIZATION_UNAVAILABLE,
    NEST_PENDING,
    NEST_IN_BATCH,
];
