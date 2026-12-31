//! Le catalogue tel que l'ADR 0007 § Nommage l'écrit, lu sur le document.
//!
//! L'ADR déclare que sa table **est** le contrat — « un trente-et-unième
//! nom demande un amendement de ce paragraphe, pas une PR d'outil ». Sans
//! ce module, le tableau recopié dans `budget.rs` et la table de l'ADR
//! pouvaient diverger en silence : élargir le seul tableau élargissait le
//! contrat sans amendement, amender le seul ADR laissait la garde
//! appliquer un catalogue périmé.
//!
//! Lire l'ADR n'est pas la tautologie que le dépôt interdit. L'interdit
//! porte sur les constantes que le **code vérifié** lit (`router()`, un
//! `const` de production) ; ici le vérifié est le serveur, et l'ADR est le
//! document qui énonce ce qu'il doit publier.

use std::fs;
use std::path::PathBuf;

use crate::testing::TestResult;

/// Le titre sous lequel la table du catalogue vit.
const TITRE: &str = "#### Le catalogue, arrêté à trente noms";

/// La phrase qui ferme la liste des domaines.
const FERMETURE: &str = "Les domaines sont une liste fermée : ";

/// Une ligne de la table : un domaine, ses noms, et le compte qu'elle
/// annonce dans sa troisième colonne.
pub struct Rangee {
    pub domaine: String,
    pub noms: Vec<String>,
    pub compte: usize,
}

fn texte() -> Result<String, std::io::Error> {
    let racine = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/adr");
    fs::read_to_string(racine.join("0007-conventions-outils-mcp.md"))
}

/// Ce qu'une portion de markdown porte entre accents graves. Le gras
/// (`**`) vit hors des accents et ne gêne donc pas le découpage.
fn accents(portion: &str) -> Vec<String> {
    portion
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// Les rangées de la table du § Nommage, dans l'ordre du document.
pub fn catalogue() -> Result<Vec<Rangee>, Box<dyn std::error::Error>> {
    let document = texte()?;
    let corps = document
        .split_once(TITRE)
        .ok_or("titre du catalogue introuvable dans l'ADR 0007")?
        .1;
    let mut rangees = Vec::new();
    for ligne in corps.lines().skip_while(|l| !l.starts_with('|')) {
        let colonnes: Vec<&str> = ligne.split('|').collect();
        if colonnes.len() != 5 {
            break;
        }
        let domaines = accents(colonnes[1]);
        let compte: usize = match colonnes[3].trim().parse() {
            Ok(compte) => compte,
            Err(_) => continue,
        };
        rangees.push(Rangee {
            domaine: domaines.first().ok_or("rangée sans domaine")?.clone(),
            noms: accents(colonnes[2]),
            compte,
        });
    }
    Ok(rangees)
}

/// La liste fermée des domaines, lue sur la phrase qui la ferme.
pub fn domaines() -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let document = texte()?;
    let apres = document
        .split_once(FERMETURE)
        .ok_or("phrase de fermeture des domaines introuvable")?
        .1;
    let liste = apres
        .split_once(". ")
        .ok_or("fin de la liste des domaines introuvable")?
        .0;
    Ok(accents(liste))
}

/// Le contre-test de ce module : sans lui, un titre renommé ou une table
/// déplacée rendrait `catalogue()` vide, et les tests qui s'appuient
/// dessus passeraient sur une liste vide sans rien dire.
#[test]
fn the_adr_table_is_found_and_not_empty() -> TestResult {
    let rangees = catalogue()?;
    assert!(
        rangees.len() >= 10,
        "table du § Nommage lue à {} rangées : le titre ou la table ont bougé",
        rangees.len()
    );
    assert!(!domaines()?.is_empty(), "liste des domaines lue vide");
    Ok(())
}
