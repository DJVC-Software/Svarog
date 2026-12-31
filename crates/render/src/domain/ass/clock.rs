//! Les horodatages d'un script ASS : des centièmes de seconde, la seule
//! précision qu'il porte, écrits `H:MM:SS.cc`.

use std::num::NonZeroU32;

use svarog_timeline::Timecode;

use super::super::error::Error;
use super::super::overflow::overflow;

/// La base des centièmes de seconde.
const CENTIS_PER_SECOND: NonZeroU32 = match NonZeroU32::new(100) {
    Some(den) => den,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// `time` en centièmes de seconde, au plus proche.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si `time` ne s'écrit pas en centièmes.
pub(super) fn centis(time: Timecode) -> Result<u64, Error> {
    let centis = time
        .rescale_round(CENTIS_PER_SECOND)
        .map_err(overflow)?
        .num();
    // Les instants d'un SRT sont positifs (`srt.rs`) : la valeur absolue
    // ne change rien, elle évite une conversion qui pourrait déborder.
    Ok(centis.unsigned_abs())
}

/// `centis` centièmes en `H:MM:SS.cc`.
pub(super) fn clock(centis: u64) -> String {
    let (seconds, centis) = (centis / 100, centis % 100);
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    let (hours, minutes) = (minutes / 60, minutes % 60);
    format!("{hours}:{minutes:02}:{seconds:02}.{centis:02}")
}
