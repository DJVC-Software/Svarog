//! L'aller-retour du montage riche : critère 2 de SV-117.
//!
//! Le montage est celui de `montage.rs`, et il porte ce que la fixture du
//! critère laisse mort — trous, transition, vitesse, marqueur, fichier. La
//! seconde épreuve d'ici le **relève sur le texte des deux exports** au lieu de
//! l'affirmer : sans elle, le critère serait creux.
//!
//! **Ce que le ré-export ne peut pas rendre**, mesuré dans cette exécution :
//! l'index des médias. L'import n'en tient pas un (`media.rs` de la lecture), le
//! projet relu n'en a donc aucun, et son ré-export écrit un
//! `MissingReference.1` là où le départ écrivait une `ExternalReference.1` avec
//! son `target_url` — sept lignes d'écart sur ce montage. C'est l'obstacle 1
//! appliqué à l'index : le texte attendu du ré-export est celui du **même
//! montage sans index**, et c'est une égalité d'octets pleine, non une
//! tolérance.

use super::montage::{montage, noted, source_media, source_path, unindexed};
use super::*;

/// Les schémas que `multitrack()` n'écrit jamais et que ce montage écrit.
const DEAD_SCHEMAS: [&str; 5] = [
    "Gap.1",
    "Transition.1",
    "LinearTimeWarp.1",
    "Marker.2",
    "ExternalReference.1",
];

/// Critère 2 : l'aller-retour du montage riche rend le même montage, ne perd
/// rien, et se ré-exporte au caractère près — au texte du même montage sans
/// index, seule chose que le format ne porte pas.
///
/// Tombe sur : un trou de tête qui ne place pas le clip suivant, un trou de
/// queue qui devient un item, une transition dont la durée n'est pas la somme
/// des deux décalages, une transition posée sur la coupe du clip sortant, une
/// vitesse perdue ou arrondie, un marqueur sans sa teinte ou sans sa note, une
/// URL qui ne retrouve pas son média.
#[test]
fn the_rich_round_trip_gives_back_the_same_tracks_markers_and_regions() -> TestResult {
    let source = montage()?;
    let text = exported(&source)?;
    let mut resolver = Resolutions::default().knows(source_path(), source_media()?);
    let report = back(&text, &mut resolver)?;
    let after = &report.project.timeline;
    assert_eq!(after.tracks(), source.timeline.tracks());
    assert_eq!(after.markers(), source.timeline.markers());
    assert_eq!(after.regions(), source.timeline.regions());
    assert_eq!(report.dropped, Vec::new());
    assert_eq!(exported(&report.project)?, exported(&unindexed()?)?);
    assert_eq!(after.tracks().len(), 2);
    assert_eq!(after.markers().iter().count(), 1);
    assert_eq!(resolver.calls(), [source_path()]);
    Ok(())
}

/// L'index des médias ne traverse pas l'OTIO, et l'aller-retour le perd :
/// l'export de départ nomme un fichier, celui du projet relu n'en nomme aucun.
/// Les deux textes sont relevés dans cette exécution, et l'écart est **celui-là
/// seul** — l'épreuve précédente compare le reste au caractère.
///
/// Tombe sur : un import qui écrirait dans l'index du projet, ce que le port
/// seul a le droit de faire ; un export qui cesserait d'écrire l'URL d'un média
/// que l'index porte.
#[test]
fn the_index_of_medias_does_not_come_back_from_a_file() -> TestResult {
    let text = exported(&montage()?)?;
    let mut resolver = Resolutions::default().knows(source_path(), source_media()?);
    let report = back(&text, &mut resolver)?;
    assert_eq!(report.project.media, MediaIndex::default());
    assert_eq!(text.matches("ExternalReference.1").count(), 1);
    assert_eq!(text.matches("target_url").count(), 1);
    let again = exported(&report.project)?;
    assert_eq!(again.matches("ExternalReference.1").count(), 0);
    assert_eq!(again.matches("target_url").count(), 0);
    Ok(())
}

/// Ce montage écrit bien les cinq schémas que la fixture du critère laisse
/// morts, et la fixture ne les écrit pas : les deux moitiés sont relevées sur le
/// texte des deux exports, dans cette exécution.
///
/// Tombe sur : un montage riche qui perdrait l'un des cinq — l'épreuve du
/// critère deviendrait creuse sans que rien ne le dise.
#[test]
fn the_rich_montage_writes_the_schemas_multitrack_never_writes() -> TestResult {
    let rich = exported(&montage()?)?;
    let fixture = exported(&project(fixtures::multitrack()?))?;
    for schema in DEAD_SCHEMAS {
        let quoted = format!("\"{schema}\"");
        assert!(rich.contains(&quoted), "{schema} absent du montage riche");
        assert!(
            !fixture.contains(&quoted),
            "{schema} présent dans multitrack"
        );
    }
    Ok(())
}

/// Une note vide ne revient pas : rien dans le fichier ne la distingue de son
/// absence, et c'est le seul écart que l'obstacle 1 prédit sur ce montage.
///
/// L'épreuve dit les deux faits : les marqueurs ne sont **pas** égaux à ceux du
/// départ, et le texte de l'export est le même pour les deux montages — celui
/// dont la note est vide et celui qui n'en a pas. C'est la non-injectivité de
/// `to_otio`, tenue à l'octet.
///
/// Tombe sur : un rapport qui prétendrait que l'aller-retour est une identité,
/// une lecture qui rendrait `Some("")` d'un `comment` vide.
#[test]
fn an_empty_note_does_not_come_back() -> TestResult {
    let source = noted(montage()?, Some(String::new()))?;
    let text = exported(&source)?;
    let mut resolver = Resolutions::default().knows(source_path(), source_media()?);
    let report = back(&text, &mut resolver)?;
    let after = &report.project.timeline;
    assert_eq!(after.tracks(), source.timeline.tracks());
    assert_ne!(after.markers(), source.timeline.markers());
    assert_eq!(report.dropped, Vec::new());
    assert_eq!(
        exported(&report.project)?,
        exported(&noted(unindexed()?, None)?)?
    );
    let marker = after.markers().iter().next().ok_or("aucun marqueur")?;
    assert_eq!(marker.note, None);
    assert_eq!(marker.label, "Relire");
    Ok(())
}

/// Ce que l'index coûte au ré-export, **relevé dans cette exécution** : l'export
/// de départ fait 305 lignes, celui du projet relu 292 — treize de moins, celles
/// de l'`ExternalReference.1` et de son `target_url` remplacées par un
/// `MissingReference.1`. Les trois nombres sont recopiés à la main.
///
/// L'épreuve tient un chiffre du ticket : sans elle, « treize lignes » serait une
/// affirmation que personne ne peut rejouer. Elle tombe donc dès que la forme
/// écrite d'une référence change, et c'est ce qu'on lui demande.
#[test]
fn the_index_costs_thirteen_lines_of_the_re_export() -> TestResult {
    let text = exported(&montage()?)?;
    let mut resolver = Resolutions::default().knows(source_path(), source_media()?);
    let again = exported(&back(&text, &mut resolver)?.project)?;
    assert_eq!(text.lines().count(), 305);
    assert_eq!(again.lines().count(), 292);
    Ok(())
}

/// Pourquoi un trou se lit par sa durée et jamais par son début : sur ce montage,
/// **notre export écrit le curseur absolu** dans le `start_time` d'un trou de
/// queue — `75/25`, trois secondes, recopié à la main — et zéro dans celui d'un
/// trou de tête, où le curseur est nul. `opentimelineio` 0.18.1 y écrit zéro dans
/// les deux cas (obstacle 4). Lire ce début placerait donc les items d'une piste
/// ailleurs selon qui a écrit le fichier.
///
/// Tombe sur : un export qui cesserait d'y écrire le curseur — la raison d'être
/// de la règle de `read/child.rs` disparaîtrait sans que rien ne le dise.
#[test]
fn the_export_writes_the_absolute_cursor_in_the_start_time_of_a_gap() -> TestResult {
    let text = exported(&montage()?)?;
    let document: serde_json::Value = serde_json::from_str(&text)?;
    let second = &document["tracks"]["children"][1]["children"];
    let written: Vec<String> = second
        .as_array()
        .ok_or("les enfants de V2 ne sont pas une liste")?
        .iter()
        .map(|child| {
            let start = &child["source_range"]["start_time"];
            format!(
                "{} {}/{}",
                child["OTIO_SCHEMA"], start["value"], start["rate"]
            )
        })
        .collect();
    assert_eq!(
        written,
        [
            "\"Gap.1\" 0/25",
            "\"Clip.1\" 0/25",
            "\"Clip.1\" 0/25",
            "\"Gap.1\" 75/25",
        ]
    );
    Ok(())
}
