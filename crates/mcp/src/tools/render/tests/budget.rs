//! Une page pleine des lignes les plus chères tient sous le plafond de
//! l'ADR 0007.
//!
//! La mesure part ici de `MAX_LIMIT`, et c'est le seul test qui l'importe
//! au lieu de l'écrire : ce qu'il affirme n'est pas la valeur de la borne
//! mais qu'*une page pleine*, quelle que soit cette borne, tient sous les
//! 64 Kio. Porter le maximum à deux cents le ferait tomber, ce qui est
//! exactement son office.
//!
//! **La ligne la plus chère n'est pas un refus.** Les vingt-trois
//! exemplaires d'erreurs sont tous bornés — aucune variante de
//! `render::Error` ne porte de `String` ni de `PathBuf`, ses messages ne
//! s'écrivent que sur des énumérations et des nombres. La seule longueur
//! que l'agent choisit est `file_name`, recopié de l'`output` qu'il a
//! demandé, et c'est donc un rendu **abouti** qui pèse le plus lourd. Ne
//! peser que des refus mesurerait ce que l'outil ne risque pas.
//!
//! Possible parce que l'objet d'un rendu est une fonction libre sur un
//! [`RenderEntry`], dont les champs sont publics : aucune file n'est
//! nécessaire pour peser une ligne.

use std::error::Error as StdError;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};
use svarog_render::{RenderEntry, RenderId, RenderResult, RenderStatus, fixtures};
use svarog_timeline::Timecode;

use crate::testing::TestResult;

use super::super::paging::{MAX_LIMIT, cursor};
use super::super::{MAX_RESPONSE_BYTES, report};

/// Un identifiant de vingt chiffres : ce qu'une longue session finit par
/// donner, et la ligne la plus chère à écrire.
const COSTLY: u64 = u64::MAX;

/// Ce qu'un système de fichiers accepte de plus long pour un nom.
const LONGEST_NAME: usize = 255;

/// Un caractère hors ASCII de trois octets en UTF-8 : un nom de fichier
/// n'est pas tenu d'être ASCII, et c'est la borne haute d'un nom valide.
const WIDE: char = '漢';

/// L'identifiant du domaine sur cet entier, par sa relecture — la seule
/// porte hors du crate.
fn id(raw: u64) -> Result<RenderId, Box<dyn StdError>> {
    Ok(serde_json::from_value(json!(raw))?)
}

/// La ligne d'un rendu abouti dont le nom de fichier est le plus long
/// qu'un système accepte, en caractères de trois octets.
fn done() -> Result<Value, Box<dyn StdError>> {
    let name: String = std::iter::repeat_n(WIDE, LONGEST_NAME).collect();
    let entry = RenderEntry {
        id: id(COSTLY)?,
        status: RenderStatus::Done(RenderResult {
            path: PathBuf::from("rendus").join(name),
            duration: Timecode::new(359_999, 1)?,
            elapsed: Duration::from_millis(359_999_999),
        }),
    };
    Ok(report::render(&entry))
}

/// La plus chère des lignes que l'outil puisse écrire : les vingt-trois
/// exemplaires d'erreurs du domaine, et le rendu abouti au nom le plus
/// long.
fn costliest() -> Result<Value, Box<dyn StdError>> {
    let mut widest: Option<Value> = Some(done()?);
    for error in fixtures::errors()? {
        let entry = RenderEntry {
            id: id(COSTLY)?,
            status: RenderStatus::Failed(error),
        };
        let row = report::render(&entry);
        if widest
            .as_ref()
            .is_none_or(|kept| kept.to_string().len() < row.to_string().len())
        {
            widest = Some(row);
        }
    }
    widest.ok_or_else(|| "aucun exemplaire d'erreur".into())
}

/// La ligne d'un rendu abouti au nom le plus long est bien la plus chère :
/// si un refus la dépassait un jour, le commentaire de `MAX_LIMIT` —
/// dont l'arithmétique est écrite sur celle-ci — mentirait.
#[test]
fn a_done_row_with_the_longest_file_name_is_the_costliest_of_all() -> TestResult {
    let widest = costliest()?.to_string().len();
    assert_eq!(widest, done()?.to_string().len(), "un refus pèse plus");
    Ok(())
}

/// Un dépassement est un refus, jamais une troncature : la borne doit
/// donc être choisie pour qu'une page pleine n'en produise jamais.
#[test]
fn a_full_page_of_the_costliest_rows_fits_under_the_budget() -> TestResult {
    let row = costliest()?;
    let renders: Vec<Value> = std::iter::repeat_n(row, MAX_LIMIT as usize).collect();
    // Une page vide tiendrait sous n'importe quel plafond : c'est bien
    // une page pleine qui est pesée.
    assert_eq!(renders.len(), MAX_LIMIT as usize);
    let page = json!({ "renders": renders, "next_cursor": cursor(id(COSTLY)?) });
    let bytes = page.to_string().len();
    assert!(
        bytes <= MAX_RESPONSE_BYTES,
        "page pleine de {bytes} octets, au plus {MAX_RESPONSE_BYTES}"
    );
    Ok(())
}
