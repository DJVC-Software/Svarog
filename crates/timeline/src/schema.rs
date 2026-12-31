//! Les endroits où le derive ne suffit pas, et pourquoi.
//!
//! Le schéma publié du fichier de projet (SV-118, ADR 0015) est dérivé des
//! types qui l'écrivent : `schemars` honore `try_from`/`into`, donc les
//! fractions sortent en chaîne et les cartes gardent leurs clés sans qu'on
//! redise la forme. Trois formes y échappent, chacune pour une raison mesurée,
//! et c'est ici qu'elles se posent — pas dans le fichier du type, que cela
//! ferait grossir sans l'éclairer.
//!
//! Le prix est nommé : un schéma écrit à la main redit une forme, donc peut
//! la démentir. Ce qui l'en empêche est dans `project` : la validation du
//! corpus confronte les deux à de vrais réglages et à un vrai groupe de liens,
//! et une épreuve de structure tient la borne que chacun ajoute.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::animated::Animated;
use crate::ids::ClipId;
use crate::level::Level;
use crate::timecode::Timecode;

/// Résolution de sortie : deux entiers non nuls.
///
/// `#[schemars(inner(range(min = 1)))]` sur un `(u32, u32)` n'a aucun effet —
/// les `prefixItems` restent à `minimum: 0` (mesuré) —, alors que
/// [`TimelineSettings::new`](crate::TimelineSettings) refuse une dimension
/// nulle. Sans cette borne, le schéma annoncerait des fichiers que le lecteur
/// refuse.
pub(crate) struct Resolution;

impl JsonSchema for Resolution {
    fn schema_name() -> Cow<'static, str> {
        "Resolution".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let side = json_schema!({ "type": "integer", "format": "uint32", "minimum": 1 });
        json_schema!({
            "type": "array",
            "prefixItems": [side, side],
            "minItems": 2,
            "maxItems": 2
        })
    }
}

/// Les membres d'un groupe de liens : au moins deux, et les doublons admis.
///
/// Deux écarts au derive, en sens contraires. Le `BTreeSet` fait naître
/// `uniqueItems: true`, plus strict que le lecteur : `[1, 1, 6]` est accepté
/// par `Project::from_json`, l'ensemble dédupliquant en silence (mesuré). Un
/// schéma qui refuse ce que le lecteur accepte ment, donc la contrainte tombe.
/// À l'inverse `minItems: 2` s'ajoute, parce que
/// [`LinkError::TooFewMembers`](crate::LinkError::TooFewMembers) refuse un
/// groupe plus court.
///
/// `items` vient du générateur, pas d'un `$ref` recopié : c'est ce qui
/// empêche ce schéma de désigner un type qui n'existe plus.
pub(crate) struct Members;

impl JsonSchema for Members {
    fn schema_name() -> Cow<'static, str> {
        "Members".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let items = generator.subschema_for::<ClipId>();
        json_schema!({ "type": "array", "items": items, "minItems": 2 })
    }
}

/// Un réglage borné (SV-396) : l'entier que le fichier porte, bornes
/// comprises. Le derive ne lit pas les paramètres constants du type, et
/// un schéma sans bornes annoncerait des fichiers que le lecteur refuse.
impl<const MIN: i32, const MAX: i32> JsonSchema for Level<MIN, MAX> {
    fn schema_name() -> Cow<'static, str> {
        format!("Level_{MIN}_{MAX}").replace('-', "m").into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "integer", "format": "int32", "minimum": MIN, "maximum": MAX })
    }
}

/// Un réglage fixe ou animé (SV-422) : l'entier borné d'avant, ou
/// `{"keys": […]}`. Écrit à la main pour la même raison que [`Level`] :
/// le derive ne lit pas les paramètres constants, et il faut dire qu'une
/// liste d'images clés n'est jamais vide. Une définition par jeu de
/// bornes, que les membres de même bornes partagent.
impl<const MIN: i32, const MAX: i32> JsonSchema for Animated<MIN, MAX> {
    fn schema_name() -> Cow<'static, str> {
        format!("Animated_{MIN}_{MAX}").replace('-', "m").into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let value = generator.subschema_for::<Level<MIN, MAX>>();
        let at = generator.subschema_for::<Timecode>();
        let key = json_schema!({
            "type": "object",
            "properties": {
                "at": at,
                "value": value,
                "ease": { "type": "string", "enum": ["linear", "ease"], "default": "linear" }
            },
            "required": ["at", "value"],
            "additionalProperties": false
        });
        json_schema!({
            "anyOf": [
                value,
                {
                    "type": "object",
                    "properties": { "keys": { "type": "array", "items": key, "minItems": 1 } },
                    "required": ["keys"],
                    "additionalProperties": false
                }
            ]
        })
    }
}
