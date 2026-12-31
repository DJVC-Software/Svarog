//! Le contenu d'un calque texte, point de code par point de code.
//!
//! SV-212 refuse dans ce contenu tout caractère de commande (catégorie `Cc`)
//! sauf la tabulation et le saut de ligne, et le schéma publié le dit par un
//! `pattern` écrit à la main, en intervalles. Un motif écrit à la main redit
//! une règle, donc peut la démentir : chaque point de code de U+0000 à U+00FF
//! — la catégorie entière et ce qui la borde — est jugé ici par `serde` sur
//! [`TextLayer`], la seule autorité, et par boon sur le `$def` publié.
//!
//! Le compte des refus est asserté contre la définition de `Cc`, jamais
//! contre le motif : deux juges qui accepteraient tout seraient d'accord, et
//! l'épreuve ne dirait rien.

use std::error::Error as StdError;

use serde_json::Value;
use svarog_timeline::TextLayer;

use crate::corpus;
use crate::validator::Validator;

type R<T> = Result<T, Box<dyn StdError>>;

/// U+0000–U+001F et U+007F–U+009F, moins U+0009 et U+000A.
const CC_REFUSED: usize = 32 + 33 - 2;

/// Au-delà de U+00FF : un séparateur de ligne, une marque d'ordre d'octets
/// et un point de code hors BMP, qu'aucun des deux juges ne doit refuser.
const BEYOND: [u32; 3] = [0x2028, 0xFEFF, 0x1_F600];

/// Le premier calque du projet de référence, en valeur.
fn first_layer() -> R<Value> {
    let root: Value = serde_json::from_str(corpus::REFERENCE)?;
    root["timeline"]["tracks"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|track| track["layers"].as_array()?.first())
        .cloned()
        .ok_or_else(|| "le projet de référence ne porte aucun calque".into())
}

/// T12 — le motif du contenu dit oui et non là où le calque dit oui et non.
#[test]
fn le_motif_du_contenu_dit_oui_et_non_ou_le_calque_dit_oui_et_non() -> R<()> {
    let validator = Validator::of_def(crate::PUBLISHED, "TextLayer")?;
    let layer = first_layer()?;
    let mut wrong = Vec::new();
    let mut refused = 0usize;
    for c in (0..=0xFF).chain(BEYOND).filter_map(char::from_u32) {
        let mut value = layer.clone();
        value["content"] = Value::String(format!("a{c}b"));
        let by_reader = serde_json::from_value::<TextLayer>(value.clone()).is_ok();
        let by_schema = validator.accepts_value(&value);
        if by_reader != by_schema {
            wrong.push(format!(
                "U+{:04X} : lecteur={by_reader} schéma={by_schema}",
                u32::from(c)
            ));
        }
        refused += usize::from(!by_reader);
    }
    assert!(
        wrong.is_empty(),
        "{} point(s) de code où le motif et le calque divergent :\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert_eq!(
        refused, CC_REFUSED,
        "le lecteur ne refuse plus la catégorie Cc"
    );
    Ok(())
}
