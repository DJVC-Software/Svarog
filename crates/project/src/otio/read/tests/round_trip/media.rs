//! Le port des médias, éprouvé par l'import entier : critère 4 de SV-117.
//!
//! L'aller-retour de `fixtures::multitrack()` n'appelle le port **nulle part**
//! — son index est vide, ses trois clips-média sortent en `MissingReference.1`
//! et ses deux calques en `GeneratorReference.1`, aucun des cinq avec un
//! `target_url` (obstacle 3) —, et un critère qui s'arrête là ne mesure pas la
//! seconde étape du ticket. Le montage de `rich.rs` écrit une `ExternalReference.1`
//! avec son `target_url` : c'est par lui que le port est appelé, et par lui
//! que ses refus se jouent.
//!
//! Ce que les épreuves d'ici fixent, et que les épreuves unitaires de
//! `read/media/` ne peuvent pas fixer : le chemin **que l'import présente**
//! quand l'URL vient d'un export réel, et ce que le projet entier devient
//! quand le port ne reconnaît pas ce chemin.
//!
//! Aucun fichier n'existe sur le disque : le double répond d'une table, et le
//! garde est [`Anywhere`]. Un texte OTIO n'est pas un oracle d'existence.

use svarog_timeline::MediaId;

use super::montage::{montage, source_media};
use super::*;
use crate::port::Unresolved;

/// L'endroit du clip qui joue le fichier : le premier de la première piste.
const AT: &str = "tracks.children[0].children[0]";

/// L'URL que l'export écrit pour ce clip, recopiée à la main — `url.rs` la
/// décode, et c'est le chemin qu'elle désigne que le port reçoit.
fn url() -> &'static str {
    if cfg!(windows) {
        "file:///C:/projets/p/clip.mp4"
    } else {
        "file:///projets/p/clip.mp4"
    }
}

/// Le chemin attendu, écrit à la main dans la forme de l'OS : recopié, non
/// dérivé de la lecture qu'on éprouve.
fn expected_path() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\projets\p\clip.mp4")
    } else {
        PathBuf::from("/projets/p/clip.mp4")
    }
}

/// Le média du premier clip du projet relu.
fn played(report: &ImportReport) -> Result<Option<MediaId>, Box<dyn StdError>> {
    let track = report
        .project
        .timeline
        .tracks()
        .first()
        .ok_or("aucune piste")?;
    let clip = track.clips().values().next().ok_or("aucun clip")?;
    Ok(Some(clip.media))
}

/// Le port reçoit le chemin que l'URL désigne, une fois, et l'identité qu'il
/// rend est celle que le clip joue.
///
/// Tombe sur : un import qui résout contre le répertoire du fichier au lieu du
/// chemin absolu de l'URL, qui présente l'URL brute au port, ou qui prend
/// l'identité écrite sans rien demander — le chemin attendu est recopié, et le
/// double dit lequel il a reçu.
#[test]
fn the_resolver_is_asked_for_the_path_the_url_designates() -> TestResult {
    let text = exported(&montage()?)?;
    assert!(text.contains(url()), "URL attendue absente de l'export");
    let mut resolver = Resolutions::default().knows(expected_path(), source_media()?);
    let report = back(&text, &mut resolver)?;
    assert_eq!(resolver.calls(), [expected_path()]);
    assert_eq!(played(&report)?, Some(source_media()?));
    assert_eq!(report.dropped, Vec::new());
    Ok(())
}

/// Les quatre refus du port donnent la **même** entrée de rapport, et le clip
/// garde l'identité que le fichier nommait : l'index de l'appelant la porte
/// peut-être encore, et le chargement d'un projet sait retrouver son fichier.
///
/// « Absent » et « une empreinte qui diffère » sont deux de ces quatre refus :
/// distinguer les deux dans le rapport ferait d'un texte OTIO un oracle
/// d'existence sur le disque de celui qui sert.
///
/// Tombe sur : un rapport qui nommerait la raison, un clip qui perdrait son
/// média faute d'URL résolue, une lecture qui refuserait l'import entier.
#[test]
fn the_four_refusals_leave_the_same_report_and_the_written_identity() -> TestResult {
    let text = exported(&montage()?)?;
    let refusals = [
        Unresolved::Missing,
        Unresolved::Unreadable,
        Unresolved::OtherContent,
        Unresolved::IndexClosed,
    ];
    for refusal in refusals {
        let mut resolver = Resolutions::default().otherwise(refusal);
        let report = back(&text, &mut resolver)?;
        assert_eq!(resolver.calls(), [expected_path()], "{refusal:?}");
        assert_eq!(played(&report)?, Some(source_media()?), "{refusal:?}");
        assert_eq!(
            report.dropped,
            vec![Dropped {
                at: AT.to_owned(),
                kind: DroppedKind::Media {
                    url: url().to_owned(),
                },
            }],
            "{refusal:?}"
        );
        assert_eq!(
            report.dropped[0].to_string(),
            format!("{AT} : média « {} » non résolu", url()),
            "{refusal:?}"
        );
    }
    Ok(())
}

/// Une URL qui désigne un **autre** média que celui que le fichier nommait :
/// le clip joue ce qui est là, et le rapport nomme l'identité perdue. C'est le
/// cas d'une source remplacée depuis l'export.
///
/// Tombe sur : une lecture qui préférerait l'identité écrite à ce que l'index
/// reconnaît — le clip jouerait alors une entrée dont rien n'a vérifié que
/// c'est bien ce fichier-là —, ou qui remplacerait sans le dire.
#[test]
fn an_url_that_resolves_otherwise_replaces_the_identity_and_says_it() -> TestResult {
    let text = exported(&montage()?)?;
    let other: MediaId = serde_json::from_str("9")?;
    let mut resolver = Resolutions::default().knows(expected_path(), other);
    let report = back(&text, &mut resolver)?;
    assert_eq!(played(&report)?, Some(other));
    assert_eq!(
        report.dropped,
        vec![Dropped {
            at: AT.to_owned(),
            kind: DroppedKind::Identity {
                media: source_media()?,
            },
        }]
    );
    assert_eq!(
        report.dropped[0].to_string(),
        format!("{AT} : identité de média MediaId(2) non portée")
    );
    Ok(())
}
