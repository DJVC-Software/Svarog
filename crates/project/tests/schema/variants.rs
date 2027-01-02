//! Les énumérations : ce que le schéma publie, contre ce que `serde` nomme.
//!
//! L'oracle n'est pas le schéma, c'est le message par lequel `serde` refuse une
//! variante inconnue — « unknown variant `Zzz`, expected one of … ». C'est la
//! seule liste qui vienne du type lui-même et non du générateur de schéma :
//! asserter les `const` du schéma contre le schéma ne garderait rien.
//!
//! L'épreuve juge le fichier **commité**. C'est ce qui la rend capable de
//! tomber : une variante ajoutée en Rust apparaît dans le schéma dérivé et dans
//! le message de `serde`, donc les deux resteraient d'accord si on lisait le
//! schéma fraîchement engendré. Face au fichier commité, la variante manque, et
//! l'épreuve le dit — là où la validation d'instances ne peut rien voir, une
//! variante que personne n'écrit n'étant dans aucun fichier.
//!
//! `Stream` n'est pas ici : ses variantes sont des structures, pas des chaînes,
//! et le schéma les publie en enveloppes objet et non en `const`.
//!
//! `TransitionKind` a depuis SV-552 une variante `untagged`, la référence
//! d'une transition d'extension : `serde` ne liste plus ses variantes en
//! refusant un nom inconnu. Son oracle est ce que `serde` écrit de chacune
//! des formes de `TransitionKind::ALL`, encore le type lui-même ; et le
//! schéma les publie sous `anyOf`, à côté de la référence.

use std::error::Error as StdError;

use serde::de::DeserializeOwned;
use serde_json::Value;
use svarog_media::ColorRange;
use svarog_timeline::{Align, Anchor, MarkerColor, RegionKind, TrackKind, TransitionKind};

type R<T> = Result<T, Box<dyn StdError>>;

/// Un texte qu'aucune énumération ne nomme : c'est le refus qui porte la liste.
const UNKNOWN: &str = "Zzz-une-variante-que-personne-ne-nomme";

/// Les variantes que `serde` nomme en refusant [`UNKNOWN`].
fn serde_variants<T: DeserializeOwned>() -> Vec<String> {
    match serde_json::from_value::<T>(Value::String(UNKNOWN.to_owned())) {
        // Une énumération qui accepte ce texte n'est pas une énumération de
        // variantes : la liste vide fera tomber l'épreuve, et c'est juste.
        Ok(_) => Vec::new(),
        Err(error) => backticked_after_expected(&error.to_string()),
    }
}

/// Les noms entre accents graves qui suivent « expected ».
///
/// Trois formes selon le nombre de variantes : « expected one of `A`, `B`, `C` »,
/// « expected `A` or `B` », « expected `A` ». Les trois se lisent pareil.
fn backticked_after_expected(message: &str) -> Vec<String> {
    let Some((_, tail)) = message.split_once("expected") else {
        return Vec::new();
    };
    tail.split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// Les `const` du `oneOf` d'un `$def`.
///
/// Mesuré : `schemars` publie une énumération d'unités en
/// `{"oneOf": [{"const": "Left", "type": "string"}, …]}`, et non sous une clé
/// `enum`. Une épreuve écrite contre `enum` ne trouverait rien et serait vide.
fn published_variants(schema: &Value, def: &str) -> Vec<String> {
    schema
        .get("$defs")
        .and_then(|defs| defs.get(def))
        .and_then(|node| node.get("oneOf").or_else(|| node.get("anyOf")))
        .and_then(Value::as_array)
        .map(|branches| {
            branches
                .iter()
                .filter_map(|branch| branch.get("const"))
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Les sept énumérations de chaînes que le fichier porte, avec leur oracle.
fn enums() -> Vec<(&'static str, Vec<String>)> {
    vec![
        ("Align", serde_variants::<Align>()),
        ("Anchor", serde_variants::<Anchor>()),
        ("ColorRange", serde_variants::<ColorRange>()),
        ("MarkerColor", serde_variants::<MarkerColor>()),
        ("RegionKind", serde_variants::<RegionKind>()),
        ("TrackKind", serde_variants::<TrackKind>()),
        ("TransitionKind", core_transitions()),
    ]
}

/// Les noms que `serde` écrit des formes du cœur, dans l'ordre de leur
/// déclaration : celui que le schéma suit.
fn core_transitions() -> Vec<String> {
    let mut named: Vec<(usize, String)> = TransitionKind::ALL
        .iter()
        .filter_map(|kind| serde_json::to_value(kind).ok())
        .filter_map(|value| value.as_str().map(str::to_owned))
        .map(|name| (declared(&name), name))
        .collect();
    named.sort();
    named.into_iter().map(|(_, name)| name).collect()
}

/// Le rang de `name` dans la déclaration de `TransitionKind`, lu au
/// schéma commité : l'ordre seul en vient, les noms viennent du type.
fn declared(name: &str) -> usize {
    let schema: Value = serde_json::from_str(crate::PUBLISHED).unwrap_or_default();
    published_variants(&schema, "TransitionKind")
        .iter()
        .position(|published| published == name)
        .unwrap_or(usize::MAX)
}

/// Le schéma publie la référence d'une transition d'extension parmi les
/// formes d'une transition (SV-552).
#[test]
fn le_schema_publie_la_transition_d_extension() -> R<()> {
    let schema: Value = serde_json::from_str(crate::PUBLISHED)?;
    let branches = schema["$defs"]["TransitionKind"]["anyOf"]
        .as_array()
        .ok_or("TransitionKind sans anyOf")?;
    let referenced = branches
        .iter()
        .any(|branch| branch["$ref"] == "#/$defs/ExtensionTransition");
    assert!(referenced, "{branches:?}");
    assert!(schema["$defs"]["ExtensionTransition"]["properties"]["transition"].is_object());
    Ok(())
}

/// T10 — le schéma énumère exactement les variantes que `serde` énumère.
#[test]
fn le_schema_enumere_exactement_les_variantes_que_serde_enumere() -> R<()> {
    let schema: Value = serde_json::from_str(crate::PUBLISHED)?;
    let mut wrong = Vec::new();
    for (def, expected) in enums() {
        assert!(
            !expected.is_empty(),
            "{def} : serde n'a nommé aucune variante ; l'oracle est muet"
        );
        let published = published_variants(&schema, def);
        if published != expected {
            wrong.push(format!(
                "{def} : le schéma publie {published:?}, serde nomme {expected:?}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} énumération(s) divergente(s) :\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    Ok(())
}
