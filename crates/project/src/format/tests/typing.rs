//! Ce que le typage tient du texte, et qu'une valeur intermédiaire lui
//! ferait perdre : une clé en double refusée à tout niveau — par une
//! valeur, la dernière gagnerait sans un mot —, et une faute située à sa
//! ligne et sa colonne, ce qui permet de corriger un fichier écrit à la
//! main.

use crate::format::tests::{MINIMAL, TestResult, reference, refused};

/// Une clé en double à la racine est refusée par la lecture de la version ;
/// une dans un objet imbriqué ne l'est que si le typage lit le texte — par
/// une valeur intermédiaire, « Deux » gagnerait sans un mot.
///
/// Sur un fichier **au schéma courant**, donc, et c’est pourquoi
/// `MINIMAL` en est un : un fichier d’un schéma passé traverse la chaîne
/// des migrations, dont la valeur intermédiaire perd les deux
/// (`format.rs`, `read`). Ce que ce test garde est ce que le fichier
/// qu’on ouvre tous les jours garde.
#[test]
fn from_json_refuses_a_duplicate_key_at_the_root_and_in_a_nested_object() {
    let root = MINIMAL.replacen(
        r#""schema_version":3"#,
        r#""schema_version":3,"schema_version":3"#,
        1,
    );
    assert_ne!(root, MINIMAL);
    assert!(
        refused(&root).starts_with("projet en JSON : duplicate field `schema_version`"),
        "{}",
        refused(&root)
    );
    let nested = MINIMAL.replacen(r#""name":"Vide""#, r#""name":"Un","name":"Deux""#, 1);
    assert_ne!(nested, MINIMAL);
    assert!(
        refused(&nested).starts_with("projet en JSON : duplicate field `name`"),
        "{}",
        refused(&nested)
    );
}

/// La ligne et la colonne où le texte cesse d'être un projet : celles du
/// texte lu, à la clé inconnue ou à la valeur du mauvais type.
#[test]
fn from_json_locates_a_typing_error_at_its_line_and_column() -> TestResult {
    let json = reference()?.to_json()?;
    let unknown = json.replacen("\"name\": \"Référence\"", "\"title\": \"Référence\"", 1);
    assert_ne!(unknown, json);
    let error = refused(&unknown);
    assert!(
        error.starts_with("projet en JSON : unknown field `title`"),
        "{error}"
    );
    assert!(error.ends_with(&after(&unknown, "\"title\"")?), "{error}");
    let typed = json.replacen("\"created_at\": 1700000000", "\"created_at\": \"zero\"", 1);
    assert_ne!(typed, json);
    let error = refused(&typed);
    assert!(
        error.starts_with("projet en JSON : invalid type: string \"zero\", expected u64"),
        "{error}"
    );
    assert!(error.ends_with(&after(&typed, "\"zero\"")?), "{error}");
    Ok(())
}

/// « at line L column C » juste après `token` dans `text` : serde compte
/// les lignes à partir de 1 et les octets depuis le début de la ligne.
fn after(text: &str, token: &str) -> Result<String, String> {
    let start = text.find(token).ok_or_else(|| format!("pas de {token}"))?;
    let end = start + token.len();
    let line = text[..end].matches('\n').count() + 1;
    let line_start = text[..end].rfind('\n').map_or(0, |newline| newline + 1);
    Ok(format!(" at line {line} column {}", end - line_start))
}
