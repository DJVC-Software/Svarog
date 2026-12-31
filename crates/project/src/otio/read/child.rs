//! Ce qu'un enfant de piste apporte, et la place qu'il prend : `Clip.1`,
//! `Clip.2`, `Gap.1`, `Transition.1`, et tout le reste.
//!
//! OTIO n'écrit aucune position. Une piste y est une **suite** d'items, et la
//! place de chacun se déduit de ce qui le précède : ce module dit ce qu'un
//! enfant apporte et combien il prend, `track.rs` tient le curseur et sait
//! *où* il est.
//!
//! Un seul type lit les champs des quatre schémas, et la discrimination se fait
//! après, sur le nom déclaré — la forme de `reference.rs`, pour la même raison :
//! `serde` ne sait pas dire *où* un champ manque, et rien ici n'est `untagged`.
//! Deux noms anciens se lisent : `Filler.1` pour un trou, et `Clip.2` — mesuré,
//! la bibliothèque de référence réécrit nos `Clip.1` ainsi (obstacle 4).
//!
//! **Un trou donne sa durée, jamais son début.** Notre export écrit dans
//! `Gap.source_range.start_time` le curseur absolu de la timeline, là où
//! `opentimelineio` 0.18.1 y écrit zéro. Mesuré dans cette exécution, et une
//! épreuve de `tests/round_trip/rich.rs` le tient : sur le montage riche, le
//! trou de queue de V2 porte `75/25` et son trou de tête `0`. Lire ce début
//! placerait donc les items d'une piste ailleurs selon qui a écrit le fichier.
//! Seule la durée est lue, et c'est le domaine qui la juge : un intervalle du
//! montage n'est jamais vide, et une durée négative ferait reculer le curseur.
//!
//! **Ce que le montage ne porte pas tient sa place.** Une pile ou une piste
//! imbriquée, un schéma que cette lecture ne connaît pas : l'objet est nommé
//! dans `dropped` et tient exactement la durée qu'il déclare, pour que rien de
//! ce qui suit ne bouge. Son contenu n'est pas aplati — le domaine n'a pas de
//! composition imbriquée, et SV-332 le portera. **Sans `source_range`, sa durée
//! n'est pas connue** : OTIO la calcule en descendant ses enfants, ce même
//! SV-332, et la deviner déplacerait tout ce qui suit sans le dire. C'est donc
//! un refus, dont le message nomme la durée manquante plutôt que le champ.
//!
//! **Un fondu donne sa durée, jamais son emprise.** Ses deux décalages
//! s'additionnent et le domaine centre l'emprise sur la coupe : deux décalages
//! **inégaux** décrivent une emprise que le rendu ne reproduira pas, et l'écart
//! est nommé plutôt que recentré en silence ([`note_offsets`]).
//!
//! **La forme d'un fondu vient de la métadonnée.** L'export écrit
//! `Custom_Transition` pour un passage par le noir comme par le blanc :
//! `transition_type` ne les distingue pas, `metadata.svarog.kind` seul le
//! fait. D'un fichier étranger, `SMPTE_Dissolve` est le fondu enchaîné ; toute
//! autre forme — un volet, un iris — n'a pas de nom dans le montage, la
//! transition n'est pas portée et la coupe reste sans fondu.

use serde::Deserialize;
use serde_json::Value;
use svarog_timeline::{Ratio, Timecode, Transition, TransitionKind};

use super::dropped::{self, Dropped};
use super::effect::{self, Effect};
use super::meta;
use super::schema::Schema;
use super::time::{self, RationalTime};
use crate::error::Error;

/// Le fondu enchaîné d'OTIO, la seule forme que le format nomme.
const DISSOLVE: &str = "SMPTE_Dissolve";

/// La plus haute version de `Clip` que cette lecture lit. `Clip.2` est
/// mesuré : la bibliothèque de référence réécrit nos `Clip.1` ainsi, avec une
/// carte `media_references` que `played.rs` lit.
const CLIP_VERSION: u32 = 2;

/// La plus haute version des autres enfants : le format ne les a pas montés.
const ITEM_VERSION: u32 = 1;

/// Ce qu'un enfant apporte à sa piste, et la place qu'il y prend.
#[derive(Debug)]
pub(super) enum Place {
    /// Un trou : du temps, rien d'autre.
    Gap {
        /// Ce qu'il prend.
        duration: Timecode,
    },
    /// Un clip : de quoi savoir la place qu'il prend. Ce qu'il joue et son
    /// identité restent à lire (`played.rs`).
    Clip {
        /// `source_range` : la partie du média qu'il joue, en temps média.
        source: svarog_timeline::TimeRange,
        /// La vitesse que ses effets portent, celle du montage par défaut.
        speed: Ratio,
    },
    /// Une transition, que la piste pose sur la coupe où son curseur se
    /// trouve : elle ne prend aucune place dans la suite.
    Transition(Transition),
    /// Ce que le montage ne porte pas, nommé dans `dropped` : la place
    /// déclarée est tenue pour que rien de ce qui suit ne bouge. Nulle pour
    /// une transition dont la forme n'a pas de nom ici.
    Held {
        /// Ce qu'il prend.
        duration: Timecode,
    },
}

/// Les champs des enfants d'une piste, tous schémas confondus, avant que le
/// nom déclaré ne dise lesquels comptent.
#[derive(Debug, Deserialize)]
struct Fields {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: String,
    /// Lue en valeur libre : le `kind` que ce logiciel y range est une forme
    /// de fondu sur une transition et une nature de piste sur une piste
    /// imbriquée, deux types que le même champ ne peut pas porter.
    #[serde(default)]
    metadata: Value,
    source_range: Option<time::TimeRange>,
    #[serde(default)]
    effects: Vec<Effect>,
    /// Le montage annote la timeline, pas ses items : un marqueur posé sur un
    /// clip ou sur un trou n'est pas porté. `marker.rs` lira ceux de la pile.
    #[serde(default)]
    markers: Value,
    /// La teinte d'un item dans l'interface de qui l'a écrit : le montage n'en
    /// porte que sur un marqueur. Mesuré, la bibliothèque de référence l'ajoute
    /// en `null` à chaque Clip et à chaque Gap, et un `null` n'est pas une perte
    /// (`dropped.rs`).
    #[serde(default)]
    color: Value,
    transition_type: Option<String>,
    in_offset: Option<RationalTime>,
    out_offset: Option<RationalTime>,
}

/// La place que prend l'enfant lu à `at`, et ce qu'il apporte.
///
/// # Errors
///
/// [`Error::OtioField`] si un champ manque ou n'a pas le type attendu ;
/// [`Error::OtioSchemaTooNew`] si l'enfant se dit d'une version plus récente
/// que celle qui est lue ; [`Error::OtioInexactTime`] si un de ses nombres
/// n'est la fraction exacte d'aucun dénominateur raisonnable ;
/// [`Error::OtioImportTime`] si le domaine du temps refuse une de ses durées.
pub(super) fn place(object: &Value, at: &str, dropped: &mut Vec<Dropped>) -> Result<Place, Error> {
    let fields = Fields::deserialize(object).map_err(|source| Error::OtioField {
        at: at.to_owned(),
        source,
    })?;
    let schema = Schema::read(&fields.schema, at)?;
    match schema.name {
        "Clip" => {
            schema.at_most(CLIP_VERSION, at)?;
            fields.clip(at, dropped)
        }
        "Gap" | "Filler" => {
            schema.at_most(ITEM_VERSION, at)?;
            fields.gap(at, dropped)
        }
        "Transition" => {
            schema.at_most(ITEM_VERSION, at)?;
            fields.transition(at, dropped)
        }
        // Une composition imbriquée, ou un schéma que cette lecture ne connaît
        // pas : sa version ne veut rien dire pour nous, il n'y a pas de
        // plafond à lui opposer.
        _ => fields.held(at, dropped),
    }
}

impl Fields {
    /// Le clip : la partie du média qu'il joue et la vitesse à laquelle il la
    /// joue, de quoi savoir la place qu'il prend.
    fn clip(&self, at: &str, dropped: &mut Vec<Dropped>) -> Result<Place, Error> {
        self.note_item_fields(at, dropped);
        let source = self.range(at)?.bounds(&format!("{at}.source_range"))?;
        let speed = effect::speed(&self.effects, at, dropped)?.unwrap_or_default();
        Ok(Place::Clip { source, speed })
    }

    /// Le trou : sa durée, et rien d'autre.
    fn gap(&self, at: &str, dropped: &mut Vec<Dropped>) -> Result<Place, Error> {
        self.note_item_fields(at, dropped);
        self.note_effects(at, dropped);
        Ok(Place::Gap {
            duration: self.positive(at)?,
        })
    }

    /// La transition : les deux décalages additionnés, et la forme que la
    /// métadonnée ou le format nomme.
    fn transition(&self, at: &str, dropped: &mut Vec<Dropped>) -> Result<Place, Error> {
        let Some(kind) = self.shape(at, dropped)? else {
            return Ok(Place::Held {
                duration: Timecode::ZERO,
            });
        };
        let before = offset(self.in_offset.as_ref(), "in_offset", at)?;
        let after = offset(self.out_offset.as_ref(), "out_offset", at)?;
        note_offsets(before, after, at, dropped);
        let duration = before.checked_add(after).map_err(time::refusal(at))?;
        Ok(Place::Transition(Transition { kind, duration }))
    }

    /// Ce que le montage ne porte pas : nommé, et tenant la place qu'il
    /// déclare.
    fn held(&self, at: &str, dropped: &mut Vec<Dropped>) -> Result<Place, Error> {
        dropped.push(Dropped::item(at, &self.schema));
        self.note_item_fields(at, dropped);
        Ok(Place::Held {
            duration: self.positive(at)?,
        })
    }

    /// Les champs qu'un item du format porte et qu'aucun état du montage ne
    /// porte : un marqueur posé sur un item — le montage annote la timeline —,
    /// et la teinte de l'item dans l'interface de qui l'a écrit.
    fn note_item_fields(&self, at: &str, dropped: &mut Vec<Dropped>) {
        dropped::note_if_set(at, "markers", &self.markers, dropped);
        dropped::note_if_set(at, "color", &self.color, dropped);
    }

    /// La forme du fondu : la métadonnée d'abord, le nom du format ensuite,
    /// `None` si le montage n'a pas de nom pour elle. Une forme que ce
    /// logiciel a écrite et que cette lecture ne connaît pas est un refus :
    /// retomber sur `transition_type` rendrait un fondu enchaîné là où le
    /// montage en portait un autre.
    fn shape(&self, at: &str, dropped: &mut Vec<Dropped>) -> Result<Option<TransitionKind>, Error> {
        if let Some(written) = meta::svarog(&self.metadata).and_then(|block| block.get("kind")) {
            let kind = TransitionKind::deserialize(written).map_err(|source| Error::OtioField {
                at: format!("{at}.metadata.svarog.kind"),
                source,
            })?;
            return Ok(Some(kind));
        }
        let named = self
            .transition_type
            .as_deref()
            .ok_or_else(|| super::field_refusal(at, "champ « transition_type » manquant"))?;
        if named == DISSOLVE {
            return Ok(Some(TransitionKind::CrossFade));
        }
        dropped.push(Dropped::shape(at, named));
        Ok(None)
    }

    /// `source_range`, que tout enfant de piste doit déclarer.
    ///
    /// Le refus nomme le schéma et la raison — une durée inconnue —, non le
    /// champ : ce qui manque à une **composition imbriquée** sans `source_range`,
    /// forme normale d'OTIO, n'est pas le champ mais la durée, et il n'y a rien
    /// ici pour la calculer. Le déduire de l'étendue du média demanderait le
    /// média, l'additionner sur les enfants demanderait de les descendre : les
    /// deux sont SV-332. Une durée supposée déplace tout ce qui suit sans le
    /// dire, et un montage décalé en silence est pire qu'un refus qui se lit.
    fn range(&self, at: &str) -> Result<&time::TimeRange, Error> {
        self.source_range.as_ref().ok_or_else(|| {
            let detail = format!(
                "{} sans « source_range » : durée inconnue",
                self.schema.as_str()
            );
            super::field_refusal(at, &detail)
        })
    }

    /// La durée déclarée, jugée par le domaine plutôt qu'ici : c'est lui qui
    /// refuse un intervalle vide, et une durée négative ferait reculer le
    /// curseur de la piste.
    fn positive(&self, at: &str) -> Result<Timecode, Error> {
        let place = format!("{at}.source_range");
        let duration = self.range(at)?.duration(&place)?;
        let span = svarog_timeline::TimeRange::new(Timecode::ZERO, duration)
            .map_err(time::refusal(&place))?;
        Ok(span.duration())
    }

    /// Les effets d'un objet qui n'en porte aucun — un trou : nommés, jamais
    /// pris pour la vitesse de quoi que ce soit.
    fn note_effects(&self, at: &str, dropped: &mut Vec<Dropped>) {
        for (index, effect) in self.effects.iter().enumerate() {
            let at = format!("{at}.effects[{index}]");
            dropped.push(Dropped::effect(&at, effect.schema()));
        }
    }
}

/// Le décalage `name` de la transition lue à `at`.
///
/// Les deux sont exigés et lus séparément : la durée du fondu est leur somme.
fn offset(time: Option<&RationalTime>, name: &str, at: &str) -> Result<Timecode, Error> {
    time.ok_or_else(|| super::field_refusal(at, &format!("champ « {name} » manquant")))?
        .seconds(&format!("{at}.{name}"))
}

/// Nomme les deux décalages d'un fondu **dissymétrique**.
///
/// Le montage ne porte pas les deux mais leur somme, que
/// [`Transition::footprint`](svarog_timeline::Transition::footprint) centre sur
/// la coupe. Égaux, la somme centrée rend exactement l'emprise du fichier et il
/// n'y a rien à dire. Inégaux — `in_offset` d'une seconde et `out_offset` nul
/// disent `[coupe − 1 s ; coupe)` —, seule leur somme survit et ce qui sort au
/// rendu n'est plus ce que le fichier décrivait.
fn note_offsets(before: Timecode, after: Timecode, at: &str, dropped: &mut Vec<Dropped>) {
    if before == after {
        return;
    }
    dropped.push(Dropped::field(at, "in_offset"));
    dropped.push(Dropped::field(at, "out_offset"));
}

#[cfg(test)]
mod tests;
