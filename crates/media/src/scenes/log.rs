//! Ce que `scdet` écrit dans le journal de ffmpeg, et les instants qu'on
//! en tire.
//!
//! À chaque trame dont le score atteint le seuil, le filtre écrit une ligne
//! au niveau `verbose`, entre toutes celles que ffmpeg y écrit lui-même :
//!
//! ```text
//! [Parsed_scdet_0 @ 0x55d1c0] lavfi.scd.score: 85.547, lavfi.scd.time: 3.04
//! ```
//!
//! Seule la clé `lavfi.scd.time` compte : ce qui la suit est l'instant de
//! la trame, en secondes décimales, tel que `av_ts2timestr` l'écrit ; il se
//! lit chiffre à chiffre, jamais par un `f64` ([`Timecode::from_decimal`]).
//! Le score n'est pas gardé : le seuil a déjà tranché.

use svarog_timeline::Timecode;

/// Ce qui précède l'instant sur la ligne d'une coupe.
const TIME_KEY: &str = "lavfi.scd.time:";

/// Les instants de coupe, dans l'ordre où ffmpeg les a écrits — celui des
/// trames.
///
/// `Err` porte la ligne dont l'instant ne se lit pas : un journal qui
/// n'a pas la forme attendue n'est pas un média sans coupe.
pub(super) fn cuts(stderr: &[u8]) -> Result<Vec<Timecode>, String> {
    String::from_utf8_lossy(stderr)
        .lines()
        .filter_map(|line| line.split_once(TIME_KEY).map(|(_, rest)| (line, rest)))
        .map(|(line, rest)| Timecode::from_decimal(rest.trim()).map_err(|_| line.to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use svarog_timeline::Error;

    const TWO_CUTS: &str = "\
[graph -1 input from stream 0:0 @ 0x1] w:320 h:240 pixfmt:yuv420p tb:1/12800 fr:25/1
[Parsed_scdet_0 @ 0x2] lavfi.scd.score: 85.547, lavfi.scd.time: 3.04
[in#0/mov,mp4,m4a,3gp,3g2,mj2 @ 0x3] EOF while reading input
[Parsed_scdet_0 @ 0x2] lavfi.scd.score: 41.002, lavfi.scd.time: 12348.373281
frame=  151 fps=0.0 q=-0.0 Lsize=N/A time=00:00:06.04 bitrate=N/A speed=11.2x
";

    #[test]
    fn each_scdet_line_gives_its_instant_exactly_and_in_order() -> Result<(), Error> {
        let cuts = cuts(TWO_CUTS.as_bytes());
        assert_eq!(
            cuts,
            Ok(vec![
                Timecode::new(76, 25)?,
                Timecode::new(12_348_373_281, 1_000_000)?,
            ])
        );
        Ok(())
    }

    #[test]
    fn a_log_without_any_scdet_line_is_no_cut_at_all() {
        assert_eq!(cuts(b""), Ok(vec![]));
        assert_eq!(
            cuts(b"[Parsed_scdet_0 @ 0x2] lavfi.scd.score: 0.000\n"),
            Ok(vec![]),
            "un score sans instant n'est pas une coupe"
        );
    }

    #[test]
    fn an_unreadable_instant_names_its_line() {
        let line = "[Parsed_scdet_0 @ 0x2] lavfi.scd.score: 85.547, lavfi.scd.time: NOPTS";
        assert_eq!(cuts(format!("{line}\n").as_bytes()), Err(line.to_owned()));
    }
}
