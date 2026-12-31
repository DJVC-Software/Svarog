//! Ce que le schéma engendré doit dire de sa propre forme.
//!
//! Ces épreuves jugent `schema_json()`, pas le fichier commité : elles portent
//! sur le générateur. C'est `tests/schema/` qui tient le fichier, à l'octet, et
//! qui le confronte aux projets que le dépôt écrit. Les deux se composent : une
//! propriété prouvée ici vaut pour le fichier publié tant que la comparaison
//! d'octets est verte.

use std::error::Error as StdError;

use serde_json::{Map, Value};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le schéma engendré, en valeur.
fn generated() -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(&super::schema_json()?)?)
}

/// Chaque objet du schéma, avec son chemin.
fn objects(value: &Value) -> Vec<(String, &Map<String, Value>)> {
    let mut found = Vec::new();
    collect(value, "", &mut found);
    found
}

fn collect<'a>(value: &'a Value, path: &str, out: &mut Vec<(String, &'a Map<String, Value>)>) {
    match value {
        Value::Object(fields) => {
            out.push((path.to_owned(), fields));
            for (key, child) in fields {
                collect(child, &format!("{path}/{key}"), out);
            }
        }
        Value::Array(items) => {
            for (rank, child) in items.iter().enumerate() {
                collect(child, &format!("{path}/{rank}"), out);
            }
        }
        _ => {}
    }
}

/// T5 — le schéma ferme chaque objet que le lecteur ferme.
///
/// Une seule exception, nommée avec sa raison : `MediaFingerprint` est le seul
/// type du fichier sans `#[serde(deny_unknown_fields)]`
/// (`crates/media/src/domain/fingerprint.rs`), donc le seul dont l'objet publié
/// reste ouvert, alors que l'ADR 0005 écrit que chaque structure le porte.
/// SV-336 le reprend.
///
/// Retirer `deny_unknown_fields` d'un autre type ouvre un objet de plus et fait
/// tomber l'épreuve ; l'ajouter à `MediaFingerprint` sans retirer l'exception la
/// fait tomber aussi, l'exception étant alors fausse.
#[test]
fn le_schema_ferme_chaque_objet_que_le_lecteur_ferme() -> TestResult {
    let schema = generated()?;
    let closed = Some(&Value::Bool(false));
    let open: Vec<String> = objects(&schema)
        .into_iter()
        .filter(|(_, fields)| {
            fields.contains_key("properties") && fields.get("additionalProperties") != closed
        })
        .map(|(path, _)| path)
        .collect();
    assert_eq!(
        open,
        vec!["/$defs/MediaFingerprint".to_owned()],
        "la liste des objets ouverts a changé : un type a perdu ou gagné \
         deny_unknown_fields"
    );
    Ok(())
}

/// T6 — le motif d'un `Timecode` borne les clés de `transitions`.
///
/// Les transitions sont une carte dont la clé est un `Timecode`. Sans motif sur
/// le type de la clé, n'importe quel texte en serait une clé valide : mesuré,
/// `transitions` redevient alors
/// `{"type": "object", "additionalProperties": {"$ref": …}}`.
///
/// La comparaison se fait au motif que `Timecode` publie, et non à un motif
/// recopié ici, qui mentirait avec lui.
#[test]
fn le_motif_dun_timecode_borne_les_cles_de_transitions() -> TestResult {
    let schema = generated()?;
    let timecode = schema
        .pointer("/$defs/Timecode/pattern")
        .and_then(Value::as_str)
        .ok_or("Timecode ne publie plus de motif")?;
    let transitions = schema
        .pointer("/$defs/Track/properties/transitions")
        .ok_or("Track ne publie plus de transitions")?;
    assert_eq!(
        transitions.get("additionalProperties"),
        Some(&Value::Bool(false)),
        "une clé hors motif passerait"
    );
    let patterns: Vec<&String> = transitions
        .pointer("/patternProperties")
        .and_then(Value::as_object)
        .ok_or("les clés de transitions ne sont plus bornées par un motif")?
        .keys()
        .collect();
    assert_eq!(
        patterns,
        vec![timecode],
        "la clé n'est plus bornée par le motif de Timecode"
    );
    Ok(())
}

/// T7 — les tableaux `required` sont écrits triés.
///
/// Sans tri, ils sortent dans l'ordre de déclaration des champs Rust :
/// déplacer un champ dans une structure changerait le fichier publié sans rien
/// changer au contrat, et une épreuve qui tombe pour rien finit désactivée.
#[test]
fn required_est_ecrit_trie() -> TestResult {
    let schema = generated()?;
    let unsorted: Vec<String> = objects(&schema)
        .into_iter()
        .filter_map(|(path, fields)| {
            let names: Vec<&str> = fields
                .get("required")?
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .collect();
            let mut expected = names.clone();
            expected.sort_unstable();
            (names != expected).then(|| format!("{path} : {names:?}"))
        })
        .collect();
    assert!(
        unsorted.is_empty(),
        "{} tableau(x) required non trié(s) :\n{}",
        unsorted.len(),
        unsorted.join("\n")
    );
    Ok(())
}

/// T8 — la version du schéma est une constante, pas un entier quelconque.
///
/// La **valeur** est tenue par la comparaison d'octets de `tests/schema/` ;
/// l'asserter ici contre [`CURRENT_SCHEMA`](crate::CURRENT_SCHEMA), la
/// constante que le code lit pour l'écrire, ne garderait rien. Ce qui se juge
/// ici est la forme : sans le `with`, le champ sort en
/// `{"type": "integer", "format": "uint32", "minimum": 0}`, et le schéma
/// annonce alors des fichiers que `check_schema` refuse.
#[test]
fn la_version_du_schema_est_une_constante_pas_un_entier() -> TestResult {
    let schema = generated()?;
    let version = schema
        .pointer("/properties/schema_version")
        .and_then(Value::as_object)
        .ok_or("le schéma ne publie plus schema_version")?;
    assert!(
        version.contains_key("const"),
        "schema_version n'est plus une constante : {version:?}"
    );
    assert_eq!(version.len(), 1, "un const n'a besoin de rien d'autre");
    Ok(())
}

/// Aucune description ne publie de Rust.
///
/// Les doctests et les liens intra-doc partent au moment de publier. Retirer ce
/// nettoyage fait tomber l'épreuve, et le fichier publié recommencerait à
/// porter des `use svarog_timeline::…` et des chemins `crate::`.
#[test]
fn aucune_description_ne_publie_de_rust() -> TestResult {
    let schema = generated()?;
    let mut guilty = Vec::new();
    for (path, fields) in objects(&schema) {
        let Some(text) = fields.get("description").and_then(Value::as_str) else {
            continue;
        };
        assert!(!text.trim().is_empty(), "{path} : description vide");
        for token in ["```", "](", "crate::"] {
            if text.contains(token) {
                guilty.push(format!("{path} porte {token:?}"));
            }
        }
    }
    assert!(
        guilty.is_empty(),
        "{} description(s) publient du Rust :\n{}",
        guilty.len(),
        guilty.join("\n")
    );
    Ok(())
}

/// Un bloc de code part entier, et la prose autour reste.
#[test]
fn un_bloc_de_code_part_et_la_prose_reste() {
    let doc = "Un instant.\n\n```\nuse svarog_timeline::Timecode;\n# fn main() {}\n```";
    assert_eq!(super::without_code_blocks(doc), "Un instant.");
    let two = "Avant.\n\n```\ncode\n```\n\nAprès.";
    assert_eq!(super::without_code_blocks(two), "Avant.\n\nAprès.");
    assert_eq!(
        super::without_code_blocks("Rien à retirer."),
        "Rien à retirer."
    );
}

/// Les deux formes de lien intra-doc perdent leur cible et gardent leur texte ;
/// une URL et une parenthèse de prose restent intactes.
#[test]
fn un_lien_intra_doc_perd_sa_cible_et_garde_son_texte() {
    let link = "Point posé sur [`TextLayer::position`](crate::TextLayer::position).";
    assert_eq!(
        super::for_a_reader_of_json(link),
        "Point posé sur `TextLayer::position`."
    );
    let short = "Relu par [`Markers::insert`], jamais autrement.";
    assert_eq!(
        super::for_a_reader_of_json(short),
        "Relu par `Markers::insert`, jamais autrement."
    );
    let with_crate = "Durée sondée ([`crate::MediaInfo::duration`]).";
    assert_eq!(
        super::for_a_reader_of_json(with_crate),
        "Durée sondée (`MediaInfo::duration`)."
    );
    let web = "Voir [la RFC](https://www.rfc-editor.org/rfc/rfc8259).";
    assert_eq!(super::for_a_reader_of_json(web), web);
    let prose = "Intervalle `[start, end)` : `start` en fait partie.";
    assert_eq!(super::for_a_reader_of_json(prose), prose);
}

/// Les deux schémas écrits à la main bornent ce que le derive laissait passer.
///
/// Leur **forme** est confrontée à ce que les types sérialisent vraiment par la
/// validation du corpus (`tests/schema/`), qui porte de vrais réglages de
/// timeline et un vrai groupe de liens : un schéma écrit à la main qui
/// démentirait le type y serait rouge. Ce qui se juge ici est leur raison
/// d'être, celle que le derive seul ne donnait pas.
#[test]
fn les_schemas_ecrits_a_la_main_bornent_ce_que_le_derive_laissait_passer() -> TestResult {
    let schema = generated()?;
    let one = Value::from(1);
    let two = Value::from(2);

    let resolution = schema
        .pointer("/$defs/TimelineSettings/properties/resolution")
        .ok_or("les réglages ne publient plus de résolution")?;
    let sides = resolution
        .pointer("/prefixItems")
        .and_then(Value::as_array)
        .ok_or("la résolution n'est plus un tuple borné")?;
    assert_eq!(sides.len(), 2, "une résolution a deux dimensions");
    for side in sides {
        assert_eq!(
            side.get("minimum"),
            Some(&one),
            "une dimension nulle passerait, que TimelineSettings::new refuse"
        );
    }
    assert_eq!(resolution.get("maxItems"), Some(&two));

    let members = schema
        .pointer("/$defs/LinkGroup/properties/members")
        .ok_or("un groupe de liens ne publie plus ses membres")?;
    assert_eq!(
        members.get("minItems"),
        Some(&two),
        "un groupe d'un seul membre passerait, que LinkError::TooFewMembers refuse"
    );
    assert!(
        members.get("uniqueItems").is_none(),
        "uniqueItems serait plus strict que le lecteur : [1, 1, 6] est accepté \
         par Project::from_json, le BTreeSet dédupliquant en silence"
    );
    assert!(
        members.pointer("/items/$ref").is_some(),
        "les membres ne renvoient plus au $def de ClipId : la forme serait redite"
    );
    Ok(())
}
