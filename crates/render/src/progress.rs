//! Lecture de ce que ffmpeg écrit sous `-progress` : des blocs
//! `clé=valeur`, un par période de rapport, chacun clos par
//! `progress=continue` — `progress=end` pour le dernier. C'est la source
//! des [`Progress`] que l'adaptateur ffmpeg (SV-079) pousse dans le
//! [`ProgressSink`](crate::ProgressSink).
//!
//! ```text
//! frame=39
//! fps=36.76
//! stream_0_0_q=-0.0
//! bitrate=N/A
//! total_size=N/A
//! out_time_us=1718277
//! out_time_ms=1718277
//! out_time=00:00:01.718277
//! dup_frames=0
//! drop_frames=0
//! speed=1.62x
//! progress=continue
//! ```
//!
//! L'adaptateur lit le tuyau par morceaux, et le tuyau coupe où il veut :
//! [`ProgressParser::feed`] garde la ligne inachevée jusqu'au morceau
//! suivant et rend les blocs qu'un morceau achève, la même suite quel que
//! soit le découpage — `tests/progress.rs` le vérifie sur une capture
//! réelle. Ce que chaque clé veut dire, et ce qu'on fait des valeurs
//! absentes, se lit dans `block.rs` ; le pourcentage vient de la durée
//! que le rendu doit atteindre — celle de l'intervalle demandé, ou de la
//! timeline — quand l'appelant la donne, et manque sinon.

use svarog_timeline::Timecode;

use crate::domain::Progress;

use self::block::Block;

mod block;

/// Lit les blocs `-progress` de ffmpeg, morceau par morceau.
#[derive(Debug)]
pub struct ProgressParser {
    expected: Option<Timecode>,
    /// La ligne coupée par le dernier morceau, en attente de sa fin.
    pending: Vec<u8>,
    block: Block,
    finished: bool,
}

impl ProgressParser {
    /// `expected` : la durée que le rendu doit atteindre, d'où vient
    /// [`Progress::percent`] ; `None`, ou une durée qui n'est pas
    /// strictement positive, le laisse absent.
    #[must_use]
    pub fn new(expected: Option<Timecode>) -> Self {
        Self {
            expected,
            pending: Vec::new(),
            block: Block::default(),
            finished: false,
        }
    }

    /// Lit `bytes`, la suite du flux, et rend les blocs qu'ils achèvent,
    /// dans l'ordre. Une ligne coupée attend le morceau suivant ; un bloc
    /// n'est rendu qu'à sa ligne `progress=`.
    #[must_use]
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Progress> {
        self.pending.extend_from_slice(bytes);
        let mut blocks = Vec::new();
        let mut consumed = 0;
        while let Some(len) = self.pending[consumed..]
            .iter()
            .position(|&byte| byte == b'\n')
        {
            if let Some(end) = self.block.read(&self.pending[consumed..consumed + len]) {
                self.finished |= end;
                blocks.push(std::mem::take(&mut self.block).finish(self.expected));
            }
            consumed += len + 1;
        }
        self.pending.drain(..consumed);
        blocks
    }

    /// `true` dès que la ligne `progress=end` est lue : ffmpeg n'écrit
    /// plus rien après.
    #[must_use]
    pub const fn finished(&self) -> bool {
        self.finished
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::Ratio;

    use crate::domain::Percent;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    const FIRST: &str = "frame=19\nfps=0.00\nout_time_us=928798\nspeed= 3.5x\nprogress=continue\n";
    const LAST: &str = "frame=50\nfps=34.01\nout_time_us=2000000\nspeed=1.36x\nprogress=end\n";

    fn first(percent: Option<u8>) -> Result<Progress, Box<dyn StdError>> {
        Ok(Progress {
            frame: 19,
            fps: None,
            out_time: Timecode::new(928_798, 1_000_000)?,
            percent: percent.map(Percent::new).transpose()?,
            speed: Some(Ratio::new(7, 2)?),
        })
    }

    fn last(percent: Option<u8>) -> Result<Progress, Box<dyn StdError>> {
        Ok(Progress {
            frame: 50,
            fps: Some(Ratio::new(3_401, 100)?),
            out_time: Timecode::new(2, 1)?,
            percent: percent.map(Percent::new).transpose()?,
            speed: Some(Ratio::new(34, 25)?),
        })
    }

    #[test]
    fn a_block_is_returned_at_its_progress_line_and_not_before() -> TestResult {
        let mut parser = ProgressParser::new(None);
        let (body, closing) = FIRST.split_at(FIRST.len() - "progress=continue\n".len());
        assert!(parser.feed(body.as_bytes()).is_empty());
        assert_eq!(parser.feed(closing.as_bytes()), [first(None)?]);
        assert!(!parser.finished());
        Ok(())
    }

    #[test]
    fn a_line_cut_between_two_feeds_is_read_whole() -> TestResult {
        let mut parser = ProgressParser::new(None);
        let (head, tail) = FIRST.split_at(FIRST.find("9287").ok_or("instant absent")? + 2);
        assert!(parser.feed(head.as_bytes()).is_empty());
        assert_eq!(parser.feed(tail.as_bytes()), [first(None)?]);
        Ok(())
    }

    #[test]
    fn two_blocks_in_one_feed_come_in_order_and_end_finishes() -> TestResult {
        let mut parser = ProgressParser::new(Some(Timecode::new(2, 1)?));
        let both = format!("{FIRST}{LAST}");
        assert_eq!(
            parser.feed(both.as_bytes()),
            [first(Some(46))?, last(Some(100))?]
        );
        assert!(parser.finished());
        Ok(())
    }

    #[test]
    fn an_empty_feed_and_a_feed_without_a_newline_return_nothing() -> TestResult {
        let mut parser = ProgressParser::new(None);
        assert!(parser.feed(b"").is_empty());
        assert!(parser.feed(b"frame=19").is_empty());
        assert!(
            parser.feed(b"\nprogress=end").is_empty(),
            "la fin attend sa ligne"
        );
        assert!(!parser.finished());
        assert_eq!(
            parser.feed(b"\n"),
            [Progress {
                frame: 19,
                fps: None,
                out_time: Timecode::new(0, 1)?,
                percent: None,
                speed: None,
            }]
        );
        assert!(parser.finished());
        Ok(())
    }

    #[test]
    fn the_percent_needs_a_positive_expected_duration() -> TestResult {
        let mut without = ProgressParser::new(None);
        assert_eq!(without.feed(LAST.as_bytes()), [last(None)?]);
        let mut empty = ProgressParser::new(Some(Timecode::new(0, 1)?));
        assert_eq!(empty.feed(LAST.as_bytes()), [last(None)?]);
        let mut longer = ProgressParser::new(Some(Timecode::new(4, 1)?));
        assert_eq!(longer.feed(LAST.as_bytes()), [last(Some(50))?]);
        Ok(())
    }

    #[test]
    fn unknown_lines_between_the_fields_change_nothing() -> TestResult {
        let mut parser = ProgressParser::new(None);
        let (head, tail) = FIRST.split_at(FIRST.find("speed=").ok_or("vitesse absente")?);
        let noise: &[u8] = b"\nnot a field\n\xff=1\nbitrate=N/A\n";
        let stream = [head.as_bytes(), noise, tail.as_bytes()].concat();
        assert_eq!(parser.feed(&stream), [first(None)?]);
        Ok(())
    }
}
