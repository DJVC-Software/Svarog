//! Ce qu'un texte OTIO portait et que le montage ne porte pas : nommé, avec
//! sa place dans le document.
//!
//! L'import ne devine rien (SV-117) : ce qu'il ne sait pas porter, il le dit.
//! Une entrée nomme **ce que ce texte-ci portait**, jamais un champ que le
//! format aurait pu écrire et qu'il n'a pas écrit — un rapport qui liste
//! l'absent n'est plus lu.
//!
//! D'où la règle du champ non porté, et elle est mesurée :
//! `opentimelineio` 0.18.1 réécrit `"color": null` sur chaque Clip, Track,
//! Stack et Gap et `"available_image_bounds": null` sur chaque référence,
//! et notre propre export écrit `"parameters": {}` sur un générateur. Noter
//! un champ sur sa seule présence donnerait une entrée par clip sur un
//! fichier qui n'a **rien** perdu, et ce bruit-là cacherait les vraies
//! pertes. Seul ce qui porte une valeur est noté ([`note_if_set`]).
//!
//! `at` est un endroit dans le document — `tracks.children[0].effects[1]` —,
//! jamais un chemin du disque, aux mêmes conditions que celui de
//! [`Error::OtioField`](crate::error::Error::OtioField).

use std::fmt;

use serde_json::Value;
use svarog_timeline::{MediaId, Ratio};

/// Une chose que le fichier portait et que le montage ne porte pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    /// L'endroit dans le document, de la racine à l'objet concerné.
    pub at: String,
    /// Ce qui n'est pas porté.
    pub kind: DroppedKind,
}

impl Dropped {
    /// Le champ `name` de l'objet lu à `at`.
    pub(super) fn field(at: &str, name: &str) -> Self {
        Self {
            at: at.to_owned(),
            kind: DroppedKind::Field {
                name: name.to_owned(),
            },
        }
    }

    /// L'effet de schéma `schema`, qui ne devient pas une vitesse.
    pub(super) fn effect(at: &str, schema: &str) -> Self {
        Self {
            at: at.to_owned(),
            kind: DroppedKind::Effect {
                schema: schema.to_owned(),
            },
        }
    }

    /// La référence média de schéma `schema`, que cette lecture ne connaît
    /// pas ou qu'un clip ne joue pas.
    pub(super) fn reference(at: &str, schema: &str) -> Self {
        Self {
            at: at.to_owned(),
            kind: DroppedKind::Reference {
                schema: schema.to_owned(),
            },
        }
    }

    /// L'enfant de schéma `schema` d'une composition, que le montage ne porte
    /// pas.
    pub(super) fn item(at: &str, schema: &str) -> Self {
        Self {
            at: at.to_owned(),
            kind: DroppedKind::Item {
                schema: schema.to_owned(),
            },
        }
    }

    /// Le générateur `kind` que joue le clip lu à `at`, et dont le montage ne
    /// tire pas de calque.
    pub(super) fn generator(at: &str, kind: &str) -> Self {
        Self {
            at: at.to_owned(),
            kind: DroppedKind::Generator {
                kind: kind.to_owned(),
            },
        }
    }

    /// La forme de fondu que le fichier nomme `named` et que le montage ne sait
    /// pas nommer.
    pub(super) fn shape(at: &str, named: &str) -> Self {
        Self {
            at: at.to_owned(),
            kind: DroppedKind::Shape {
                named: named.to_owned(),
            },
        }
    }

    /// Le média que le fichier nomme par `url` et qui n'est pas entré dans
    /// l'index.
    pub(super) fn media(at: &str, url: &str) -> Self {
        Self {
            at: at.to_owned(),
            kind: DroppedKind::Media {
                url: url.to_owned(),
            },
        }
    }

    /// L'identité `media` que le fichier donnait au média du clip lu à `at`, et
    /// que l'index de l'appelant ne confirme pas.
    pub(super) fn identity(at: &str, media: MediaId) -> Self {
        Self {
            at: at.to_owned(),
            kind: DroppedKind::Identity { media },
        }
    }

    /// Le fondu lu à `at` que le domaine refuse de poser, dans ses mots.
    pub(super) fn fade(at: &str, source: svarog_timeline::Error) -> Self {
        Self {
            at: at.to_owned(),
            kind: DroppedKind::Fade { source },
        }
    }

    /// La vitesse `effect` que les effets du clip lu à `at` nomment, et que sa
    /// métadonnée contredit.
    pub(super) fn speed(at: &str, effect: Ratio) -> Self {
        Self {
            at: at.to_owned(),
            kind: DroppedKind::Speed { effect },
        }
    }
}

impl fmt::Display for Dropped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // La racine n'a pas de nom dans le document, et son `at` est vide
        // (`root.rs`, comme `meta.rs` pour le même endroit) : une entrée du
        // rapport se lit, et « : champ … » sans rien devant ne se lit pas.
        let at = if self.at.is_empty() {
            "la racine"
        } else {
            &self.at
        };
        write!(f, "{at} : {}", self.kind)
    }
}

/// Ce qu'une perte peut être.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DroppedKind {
    /// Un champ de l'objet qu'aucun état du montage ne porte : le `color`
    /// que la bibliothèque de référence ajoute aux items, son
    /// `available_image_bounds` sur les références, les `parameters` d'un
    /// générateur.
    Field {
        /// Le nom du champ, tel que le schéma OTIO l'écrit.
        name: String,
    },
    /// Un effet qui ne devient pas la vitesse d'un clip : un effet d'un
    /// autre schéma, un `LinearTimeWarp.1` désactivé, ou un second là où le
    /// montage n'a qu'une vitesse par clip.
    Effect {
        /// Le schéma de l'effet, version comprise.
        schema: String,
    },
    /// Une référence média que la lecture laisse : un schéma qu'elle ne
    /// connaît pas, ou une entrée de la carte `media_references` qu'aucune
    /// clé active ne désigne.
    Reference {
        /// Le schéma de la référence, version comprise.
        schema: String,
    },
    /// Un enfant d'une composition que le montage ne porte pas : une pile ou
    /// une piste imbriquée dans une piste, un schéma que cette lecture ne
    /// connaît pas, un objet qui n'est pas une piste sous la pile des pistes.
    /// Dans une piste, il tient la place que sa durée déclare, pour que rien
    /// de ce qui suit ne bouge (`child.rs`).
    Item {
        /// Le schéma de l'enfant, version comprise.
        schema: String,
    },
    /// Un générateur dont le montage ne tire pas de calque : celui d'un autre
    /// logiciel — une mire, un aplat de couleur —, ou le nôtre sans le calque
    /// que sa métadonnée devait porter. Le clip reste, sans calque : un aplat
    /// n'a ni texte, ni police, ni ancre à supposer (`text.rs`).
    Generator {
        /// Le générateur, tel que `generator_kind` le nomme.
        kind: String,
    },
    /// Une transition dont la forme n'a pas de nom dans le montage — un volet,
    /// un iris : la coupe reste, sans fondu. Y mettre un fondu enchaîné par
    /// défaut changerait ce qui sort au rendu.
    Shape {
        /// La forme, telle que `transition_type` la nomme.
        named: String,
    },
    /// Un média que le fichier nomme et qui n'est pas dans l'index : URL
    /// distante, chemin qui remonte d'un répertoire, fichier que l'appelant
    /// n'a pas résolu. **Jamais pourquoi** : dire lequel de ces cas c'est
    /// ferait d'un texte OTIO un oracle d'existence sur le disque de celui qui
    /// sert (`crate::Unresolved`). Le clip garde l'identité que la métadonnée
    /// du fichier lui donne, et n'en a aucune sans elle.
    Media {
        /// L'URL, telle que `target_url` l'écrit : celui qui a donné le texte
        /// la relit pour relier son média ailleurs.
        url: String,
    },
    /// L'identité qu'un clip donnait à son média, et que l'index de l'appelant
    /// ne confirme pas : l'URL du clip y désigne un autre média que celui que
    /// `metadata.svarog.media` nomme. Le clip joue ce qui est là, et le montage
    /// ne porte plus l'identité d'origine.
    Identity {
        /// Le média, tel que la métadonnée du fichier le nomme.
        media: MediaId,
    },
    /// Un fondu que le domaine refuse de poser : OTIO l'écrit entre deux items
    /// quelconques, le montage l'exige sur une **coupe** — un clip qui finit là,
    /// un qui commence là — et d'une durée que les deux portent. Un fondu
    /// d'entrée depuis le noir, un fondu de sortie vers un trou, un fondu plus
    /// long que le plus court de ses voisins : la coupe reste, sans fondu, et le
    /// reste du montage entre (`fade.rs`).
    Fade {
        /// La règle violée, dans les mots du domaine.
        source: svarog_timeline::Error,
    },
    /// La vitesse qu'un `LinearTimeWarp.1` du clip nomme, quand
    /// `metadata.svarog.speed` en nomme une autre. L'effet **est** porté — c'est
    /// lui qui a posé tout ce qui suit le clip (`track.rs`) —, et c'est la
    /// fraction exacte de la métadonnée que le clip joue : sous une autre plume
    /// que la nôtre les deux divergent, et un trou peut donc apparaître là où le
    /// fichier n'en montrait pas.
    Speed {
        /// La vitesse que les effets nomment, celle sur laquelle le curseur a
        /// placé ce qui suit.
        effect: Ratio,
    },
}

impl fmt::Display for DroppedKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Field { name } => write!(f, "champ « {name} » non porté"),
            Self::Effect { schema } => write!(f, "effet {schema} non porté"),
            Self::Reference { schema } => write!(f, "référence média {schema} laissée"),
            Self::Item { schema } => write!(f, "item {schema} non porté"),
            Self::Generator { kind } => write!(f, "générateur « {kind} » non porté"),
            Self::Shape { named } => write!(f, "transition de forme « {named} » non portée"),
            Self::Media { url } => write!(f, "média « {url} » non résolu"),
            Self::Identity { media } => write!(f, "identité de média {media:?} non portée"),
            Self::Fade { source } => write!(f, "fondu non porté : {source}"),
            Self::Speed { effect } => write!(
                f,
                "vitesse {}/{} de l'effet non portée",
                effect.num(),
                effect.den()
            ),
        }
    }
}

/// Note le champ `name` de l'objet lu à `at` **s'il porte une valeur**.
///
/// Un `null`, un objet vide et un tableau vide ne sont pas des pertes : le
/// fichier n'y a rien mis. C'est la règle mesurée de l'en-tête de ce module.
pub(super) fn note_if_set(at: &str, name: &str, value: &Value, into: &mut Vec<Dropped>) {
    if carries(value) {
        into.push(Dropped::field(at, name));
    }
}

/// La valeur porte-t-elle quelque chose ?
fn carries(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Object(fields) => !fields.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Bool(_) | Value::Number(_) | Value::String(_) => true,
    }
}

#[cfg(test)]
mod tests;
