//! La ligne de commande de ffmpeg : du code pur, fixé par un test à la
//! lettre près — un argument qui bouge change ce que ffmpeg rend.
//!
//! `-map 0:a:0` plutôt que `-vn` : le premier flux audio dans l'ordre du
//! conteneur, celui que la timeline lit (`index/reference.rs`) et que
//! l'extrait audio écrit ; sans `-map`, ffmpeg choisirait le flux qui a le
//! plus de canaux. `-ac 1` mixe les canaux en un : une forme d'onde par
//! média, pas une par canal.
//!
//! La durée lue se donne toujours, celle de la plage ou, sans plage, celle
//! que la sonde a vue : sans elle, ffmpeg 8.0.1 rend tout ce que le
//! décodeur sort, et sur l'AAC de `testsrc-1080p-10s.mp4` c'est 480 256
//! échantillons, pas 480 000 — le bourrage de fin de l'encodeur, 256
//! échantillons qui s'éteignent, que ffmpeg 9 retranche et ffmpeg 8 non.
//! La forme d'onde déborderait alors de 5,3 ms la durée du média, et ses
//! seaux ne tomberaient plus sur le temps de la timeline. Mesuré, `-t`
//! ramène les deux versions à 480 000 échantillons identiques.
//!
//! Début et durée se donnent avant `-i`, en secondes et microsecondes tronquées
//! (la résolution de ffmpeg, `AV_TIME_BASE`, la même règle que la
//! recherche d'une trame dans `ffmpeg_frames/seek.rs`). Pour un flux
//! audio, ce `-ss` d'entrée est exact à l'échantillon : `-accurate_seek`,
//! le défaut, jette ce qui est décodé avant l'instant — vérifié, 48
//! échantillons pour une milliseconde, sur WAV comme sur AAC dans MP4.

use std::ffi::OsString;
use std::path::Path;

use svarog_timeline::Timecode;

/// Fréquence à laquelle ffmpeg rééchantillonne : celle de la synthèse et
/// de la timeline, pour qu'un seau se convertisse en temps sans arrondi.
pub(super) const SAMPLE_RATE: u32 = 48_000;

/// Une seconde en microsecondes, la base de temps de ffmpeg.
const MICROS_PER_SECOND: i128 = 1_000_000;

/// `-v error [-ss <début>] -t <durée> -i <input> -map 0:a:0 -ac 1 -ar
/// 48000 -f f32le pipe:1` : le premier flux audio, mono, à 48 kHz, en
/// flottants sur stdout. `start` : le début de la plage, s'il y en a une ;
/// `length` : la durée à lire, celle que `span.rs` a vérifiée.
pub(super) fn arguments(input: &Path, start: Option<Timecode>, length: Timecode) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::with_capacity(18);
    args.extend(["-v", "error"].map(OsString::from));
    if let Some(start) = start {
        args.extend(["-ss".into(), seconds(start).into()]);
    }
    args.extend(["-t".into(), seconds(length).into(), "-i".into()]);
    args.push(input.into());
    let rate = SAMPLE_RATE.to_string();
    args.extend(
        [
            "-map", "0:a:0", "-ac", "1", "-ar", &rate, "-f", "f32le", "pipe:1",
        ]
        .map(OsString::from),
    );
    args
}

// Tronqué vers zéro : un instant positif est arrondi vers le bas, jamais
// après l'instant demandé. `t` est positif ou nul, vérifié par l'appelant.
fn seconds(t: Timecode) -> String {
    let micros = i128::from(t.num()) * MICROS_PER_SECOND / i128::from(t.den().get());
    format!(
        "{}.{:06}",
        micros / MICROS_PER_SECOND,
        micros % MICROS_PER_SECOND
    )
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::time::Duration;

    use svarog_platform::process::Command;
    use svarog_timeline::TimeRange;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// La ligne rejouable, telle que le journal l'écrit.
    fn command_line(start: Option<Timecode>, length: Timecode) -> String {
        Command::new(
            "ffmpeg",
            arguments(Path::new("in.mp4"), start, length),
            Duration::from_secs(1),
        )
        .to_string()
    }

    #[test]
    fn without_range_the_command_line_reads_the_first_audio_stream_for_the_probed_duration()
    -> TestResult {
        assert_eq!(
            command_line(None, Timecode::new(10, 1)?),
            "ffmpeg -v error -t 10.000000 -i in.mp4 -map 0:a:0 -ac 1 -ar 48000 -f f32le pipe:1"
        );
        Ok(())
    }

    #[test]
    fn a_range_seeks_before_the_input_and_limits_its_duration() -> TestResult {
        let range = TimeRange::new(Timecode::new(5, 2)?, Timecode::new(3, 4)?)?;
        assert_eq!(
            command_line(Some(range.start()), range.duration()),
            "ffmpeg -v error -ss 2.500000 -t 0.750000 -i in.mp4 -map 0:a:0 -ac 1 -ar 48000 \
             -f f32le pipe:1"
        );
        Ok(())
    }

    #[test]
    fn instants_are_written_in_microseconds_truncated_not_rounded() -> TestResult {
        // 1/3 s = 333 333,33… µs : tronqué, jamais 333 334.
        assert_eq!(seconds(Timecode::new(1, 3)?), "0.333333");
        assert_eq!(seconds(Timecode::new(2, 3)?), "0.666666");
        assert_eq!(seconds(Timecode::new(3_601_001, 1_000)?), "3601.001000");
        assert_eq!(seconds(Timecode::new(0, 1)?), "0.000000");
        Ok(())
    }
}
