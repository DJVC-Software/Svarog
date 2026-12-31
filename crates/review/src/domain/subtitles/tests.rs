//! Le lecteur `SubRip` de la fenêtre (`srt.rs`) : ce qu'il lit d'un texte
//! corrigé à la main, ce qu'il refuse, et la réécriture d'un seul champ
//! d'une réplique, le reste du texte octet pour octet. Chaque attendu est
//! écrit à la main depuis le texte de l'épreuve.

use std::error::Error as StdError;

use svarog_timeline::{TimeRange, Timecode};

use super::srt::{self, Change, Cue};

// La correction d'une réplique, sur le même texte.
mod correction;

type TestResult = Result<(), Box<dyn StdError>>;

/// Un texte corrigé à la main, celui de l'épreuve du lecteur de la parole :
/// marque d'ordre d'octets, fins de ligne Windows, blancs autour du
/// premier numéro, trois lignes vides entre les deux répliques, heures sur
/// un puis trois chiffres, pas de ligne vide finale.
const CORRECTED: &str = concat!(
    "\u{feff}1 \r\n0:00:01,500 --> 0:00:02,750\r\nПрва линија,\r\nдруга линија.\r\n",
    "\r\n\r\n\r\n2\r\n100:00:00,000 --> 100:00:01,000\r\nUne heure plus tard."
);

/// `[start, end)` en millièmes de seconde.
fn span(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
    let start = Timecode::new(start, 1_000)?;
    Ok(TimeRange::new(
        start,
        Timecode::new(end, 1_000)?.checked_sub(start)?,
    )?)
}

/// Les répliques de `srt`, ou une erreur qui le montre.
fn cues(srt: &str) -> Result<Vec<Cue>, String> {
    srt::cues(srt).map_err(|_| format!("refusé : {srt:?}"))
}

/// Ce que le lecteur montre d'une réplique : son numéro, son intervalle et
/// son texte.
fn shown(cue: &Cue) -> (&str, TimeRange, &str) {
    (&cue.number, cue.span, &cue.text)
}

/// Les libertés d'un éditeur sont lues comme le serveur les lit.
///
/// La mutation qu'elle tue, dans `srt.rs` : le `\r` d'une fin de ligne
/// Windows gardé dans la ligne.
#[test]
fn a_hand_corrected_file_reads_cue_by_cue() -> TestResult {
    let read = cues(CORRECTED)?;
    let expected = [
        ("1", span(1_500, 2_750)?, "Прва линија,\nдруга линија."),
        ("2", span(360_000_000, 360_001_000)?, "Une heure plus tard."),
    ];
    assert_eq!(read.iter().map(shown).collect::<Vec<_>>(), expected);
    Ok(())
}

/// Ce que le lecteur de la parole refuse, celui de la fenêtre le refuse ;
/// un texte vide, ou fait de lignes vides, ne porte aucune réplique.
///
/// La mutation qu'elle tue, dans `srt.rs` : une fin égale au début admise.
#[test]
fn what_the_server_would_refuse_does_not_read() -> TestResult {
    for refused in [
        "\n\nun\n00:00:00,000 --> 00:00:01,000\nBonjour\n",
        "1\n",
        "1\n00:00:00,000 --> 00:00:01,000\n\n2\n",
        "1\n00:00:00.000 --> 00:00:01.000\nBonjour\n",
        "1\n00:00:01,000 --> 00:00:01,000\nBonjour\n",
        "1\n00:00:02,000 --> 00:00:01,000\nBonjour\n",
        "1\n00:00:02,000 --> 00:60:00,000\nSuite\n",
    ] {
        assert!(srt::cues(refused).is_err(), "{refused:?}");
    }
    for empty in ["", "\n\n\n", "\r\n \r\n"] {
        assert_eq!(cues(empty)?, Vec::new(), "{empty:?}");
    }
    Ok(())
}

/// Le texte de la première réplique changé : ses lignes réécrites dans la
/// fin de ligne de la réplique, et rien d'autre, la marque d'ordre d'octets,
/// le blanc du numéro et la seconde réplique compris.
///
/// La mutation qu'elle tue, dans `srt.rs` : les lignes réécrites en `\n`.
#[test]
fn a_new_text_rewrites_the_lines_of_its_cue_and_nothing_else() -> TestResult {
    let first = cues(CORRECTED)?.remove(0);
    let text = Change::Text("Prva linija,\nispravljena.".to_owned());
    let expected = concat!(
        "\u{feff}1 \r\n0:00:01,500 --> 0:00:02,750\r\nPrva linija,\r\nispravljena.\r\n",
        "\r\n\r\n\r\n2\r\n100:00:00,000 --> 100:00:01,000\r\nUne heure plus tard."
    );
    assert_eq!(
        srt::rewritten(CORRECTED, &first, &text).as_deref(),
        Some(expected)
    );
    Ok(())
}

/// Un début ou une fin changés : son seul horodatage réécrit en
/// `HH:MM:SS,mmm`, la flèche et l'autre horodatage laissés tels qu'ils
/// sont écrits.
///
/// La mutation qu'elle tue, dans `srt.rs` : la fin réécrite à la place du
/// début.
#[test]
fn a_new_bound_rewrites_its_timestamp_and_nothing_else() -> TestResult {
    let read = cues(CORRECTED)?;
    let (first, second) = (&read[0], &read[1]);
    let start = Change::Start(Timecode::new(5, 4)?);
    let expected = CORRECTED.replacen("0:00:01,500 -->", "00:00:01,250 -->", 1);
    assert_eq!(srt::rewritten(CORRECTED, first, &start), Some(expected));
    let end = Change::End(Timecode::new(360_002, 1)?);
    let expected = CORRECTED.replacen("--> 100:00:01,000", "--> 100:00:02,000", 1);
    assert_eq!(srt::rewritten(CORRECTED, second, &end), Some(expected));
    Ok(())
}

/// Un instant que `SubRip` n'écrit pas ne se réécrit pas : avant zéro, ou
/// entre deux millisecondes.
///
/// La mutation qu'elle tue, dans `srt.rs` : le signe jamais regardé.
#[test]
fn an_instant_subrip_cannot_write_rewrites_nothing() -> TestResult {
    let first = cues(CORRECTED)?.remove(0);
    for at in [Timecode::new(-1, 1)?, Timecode::new(1, 3)?] {
        let start = Change::Start(at);
        assert_eq!(srt::rewritten(CORRECTED, &first, &start), None, "{at:?}");
    }
    Ok(())
}
