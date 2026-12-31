//! SV-120 — la persistance éprouvée par propriété, sur l'API publique
//! seule.
//!
//! `save(load(x)) == x` est ambigu, et pris à la lettre sur un texte
//! quelconque il est **faux** : mesuré, une clé optionnelle omise à la main
//! est acceptée et réécrite `null`, donc `to_json(from_json(t)) == t` ne
//! tient pas pour un `t` quelconque (`known.rs`). La propriété se dit donc
//! en quatre énoncés, sur un ensemble nommé.
//!
//! Soit `d` une description tirée au sort (`draw.rs`) et `p = assemble(d)`
//! le projet que les écritures du domaine en font — un refus est un échec,
//! aucun cas ne saute (`assemble.rs`, `dress.rs`) —, et `t = p.to_json()?`.
//!
//! - **P0** — le générateur est dans l'ensemble nommé :
//!   `p.timeline.validate()` est vide.
//! - **P1** — la structure survit au texte : `Project::from_json(&t)?` est
//!   égal à `p` champ par champ (`oracle::shape`).
//! - **P2** — le texte est un point fixe, à l'octet :
//!   `from_json(&t)?.to_json()? == t`. Seul énoncé qui voie la base d'une
//!   fraction, `PartialEq for Timecode` comparant par produits croisés.
//! - **P3** — le fichier est un point fixe et se charge sans violation.
//!   Seul énoncé qui emprunte la porte `Unvalidated` de `load`.
//!
//! **Sur quel ensemble.** « Tout projet valide » désigne trois ensembles
//! emboîtés, mesurés distincts : `load` accepte deux clips qui se
//! chevauchent et les rapporte ; `Project::from_json` les refuse, mais
//! accepte `ids.next: 1` avec des identifiants jusqu'à 11 ;
//! `Timeline::validate` les rapporte tous (`limits.rs`). La propriété porte
//! sur **tout projet dont `Timeline::validate()` ne rapporte rien** : le
//! seul des trois qu'un générateur peut honorer et nommer, et P0 est
//! l'épreuve qui l'épingle. Depuis SV-266, cet ensemble exige aussi chaque
//! borne de clip et de calque sur la trame, et le générateur la tire ainsi.
//!
//! **Combien de cas.** 1 000 pour P0, P1 et P2 ; 100 pour P3.
//! `PROPTEST_CASES` remplace les deux — `coverage.rs` seul l'ignore, ses
//! planchers étant relevés sur une échelle fixe. La CI de ce dépôt ne
//! démarre pas (facturation) : ce sont ces nombres, et `just test` sur un
//! poste, qui les portent, et non un job.
//!
//! Pourquoi P3 n'en prend que 100. Relevé sur ce poste, profil dev, aucun cas
//! rejoué (`PROPTEST_DISABLE_FAILURE_PERSISTENCE=1`), par `cargo nextest run
//! -p svarog-project -E 'binary(persistence)'`, **trois passages** : les seize
//! épreuves passent en 1,43 s, 1,48 s et 1,48 s. La même commande sous
//! `PROPTEST_CASES=1000`, trois passages : P3 monte à 9,7 s, 9,7 s et 11,3 s
//! — soit **10 à 11 ms par cas** — là où P2, qui joue ses mille cas dans les
//! deux réglages, reste entre 1,2 et 1,4 s, soit **1,2 à 1,4 ms par cas**.
//! Huit fois le prix pour un oracle qui n'ajoute que la
//! porte `Unvalidated` et `violations == []` : l'écriture du provisoire, le
//! `fsync`, le renommage et la relecture. Et le palier lent de `profile.ci`,
//! que `just test` emploie, signale un test à 60 s et le tue à 120 s.
//!
//! L'écart entre les trois passages est celui de la machine, pas des cas : un
//! autre poste, un autre disque liront d'autres secondes. C'est le rapport,
//! huit pour un, qui porte la décision.
//!
//! `coverage.rs` est l'épreuve qui juge le générateur : sans elle, un
//! générateur dégénéré rendrait les quatre propriétés vertes et creuses.
//! `known.rs` et `limits.rs` consignent ce que le générateur ne peut pas
//! atteindre et ce qu'il ne doit pas atteindre. Seize épreuves en tout :
//! quatre propriétés et douze nommées, dont celle d'`oracle.rs`, qui épingle
//! les clés du fichier — `shape` se construit champ par champ, et un champ
//! ajouté demain sortirait de P1 sans rien rendre rouge.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Once;

use proptest::prelude::*;
use proptest::test_runner::contextualize_config;

use svarog_project::Project;
use svarog_timeline::Violation;

mod assemble;
mod coverage;
mod draw;
mod dress;
mod forged;
mod known;
mod limits;
mod oracle;

/// Ce que rend une épreuve nommée qui n'a rien à dire de plus que « aucune
/// erreur ».
type TestResult = Result<(), Box<dyn StdError>>;

/// Les cas des trois propriétés en mémoire.
const CASES: u32 = 1_000;

/// Les cas de la propriété du fichier : un aller-retour du disque coûte de 10
/// à 11 ms sur ce poste, là où celui de la mémoire en coûte de 1,2 à 1,4.
const FILE_CASES: u32 = 100;

/// `PROPTEST_CASES` remplace le nombre, comme pour la propriété globale de
/// la timeline (SV-047).
fn config(cases: u32) -> ProptestConfig {
    contextualize_config(ProptestConfig {
        cases,
        ..ProptestConfig::default()
    })
}

/// Un fichier réutilisé d'un cas à l'autre — c'est ainsi que le `.bak` de
/// `save` est exercé —, dans le dossier temporaire du système, nommé par le
/// processus **et par `stem`** : deux exécutions ne se marchent pas dessus, et
/// deux épreuves du même binaire non plus, y compris sous `cargo test`, qui
/// les joue dans un seul processus là où nextest en donne un par épreuve.
///
/// Le dossier est balayé au premier appel : sinon le `.svarog` et le `.bak`
/// du dernier cas d'une exécution précédente seraient encore là, et la
/// première sauvegarde de celle-ci ne dirait pas ce qu'elle a écrit.
fn case_file(stem: &str) -> io::Result<PathBuf> {
    static SWEPT: Once = Once::new();
    let dir = std::env::temp_dir().join(format!("svarog-persistance-{}", std::process::id()));
    // Le dossier est absent au premier tour : son retrait n'a rien à dire, et
    // la création qui suit est, elle, une erreur si elle échoue.
    SWEPT.call_once(|| drop(fs::remove_dir_all(&dir)));
    fs::create_dir_all(&dir)?;
    Ok(dir.join(format!("{stem}.svarog")))
}

proptest! {
    #![proptest_config(config(CASES))]

    /// P0. Ce que le générateur produit est dans l'ensemble sur lequel la
    /// propriété est énoncée. Un identifiant pris ailleurs que dans le
    /// générateur de la timeline le ferait tomber, et lui seul : mesuré,
    /// `from_json` accepte un tel fichier (`limits.rs`), donc P1 et P2
    /// resteraient vertes.
    #[test]
    fn validate_finds_nothing_to_say_about_a_generated_project(spec in draw::draw()) {
        let built = assemble::assemble(&spec)?;
        prop_assert_eq!(built.project.timeline.validate(), Vec::<Violation>::new());
    }

    /// P1. Aucun champ ne se perd dans le texte — les douze de `oracle::shape`,
    /// dont le générateur d'identifiants, et `oracle::`
    /// `shape_compares_every_key_the_file_carries` épingle qu'ils sont bien
    /// tous les champs du fichier.
    ///
    /// Cette épreuve ne double pas P2, et la mutation a été jouée :
    /// `crates/timeline/src/track/serialize.rs:46`, `muted: track.muted`
    /// remplacé par `muted: false` — un champ écrit par défaut au lieu d'être
    /// lu — fait échouer **celle-ci seule**, 15 des 16 épreuves restant
    /// vertes, P2 comprise : les deux textes écrivent `false`, donc l'égalité
    /// de l'octet ne voit rien. Les deux oracles sont nécessaires, chacun
    /// aveugle à ce que l'autre voit.
    #[test]
    fn the_structure_survives_the_text_for_any_generated_project(spec in draw::draw()) {
        let mut built = assemble::assemble(&spec)?;
        let text = built.project.to_json()?;
        let mut back = Project::from_json(&text)?;
        prop_assert_eq!(oracle::shape(&mut back), oracle::shape(&mut built.project));
    }

    /// P2. Le texte est un point fixe, à l'octet.
    ///
    /// La mutation a été jouée, pas supposée :
    /// `crates/timeline/src/serialize.rs:88`, `Ok(Self { num, den })` remplacé
    /// par `Ok(Self::new(num, den.get())?)` — la « simplification » qui
    /// réduirait un `Timecode` à la lecture — fait **échouer 8 des 16
    /// épreuves** : celle-ci, P3, la couverture et cinq nommées, et **laisse
    /// P0 et P1 vertes** : `PartialEq for Timecode` compare par valeur, donc
    /// le comparateur de structure ne voit pas la base. Sans les deux
    /// `rescale` du générateur, la même mutation survivrait : relevé, les mille
    /// cas ne portent alors **aucune** fraction non réduite, et cette épreuve
    /// reste verte. C'est d'elle que le plancher de `coverage.rs` protège le
    /// vide.
    #[test]
    fn the_text_is_a_fixpoint_for_any_generated_project(spec in draw::draw()) {
        let built = assemble::assemble(&spec)?;
        let text = built.project.to_json()?;
        prop_assert_eq!(&oracle::rewrite(&text)?, &text);
    }
}

proptest! {
    #![proptest_config(config(FILE_CASES))]

    /// P3. Le fichier est un point fixe et se charge sans violation. Seule
    /// épreuve qui traverse la porte `Unvalidated`, que `from_json`
    /// n'emprunte jamais.
    #[test]
    fn the_file_is_a_fixpoint_and_loads_without_violation(spec in draw::draw()) {
        let built = assemble::assemble(&spec)?;
        let text = built.project.to_json()?;
        let passage = oracle::through_file(&built.project, &case_file("fichier")?)?;
        prop_assert_eq!(passage.violations, Vec::<Violation>::new());
        prop_assert_eq!(&passage.text, &text);
    }
}
