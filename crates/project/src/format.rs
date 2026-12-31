//! Le fichier `.svarog` (ADR 0005) : le projet en JSON canonique, et sa
//! relecture.
//!
//! Écrit : indentation de deux espaces, `schema_version` en première clé,
//! les autres clés triées à tous les niveaux (`canonical.rs`), un saut de
//! ligne final. Un projet donné produit un texte donné, sur les trois OS —
//! aux chemins de l'index près : `MediaEntry::path` et `proxy` sont des
//! `PathBuf` écrits tels que l'index les tient, antislashs compris sous
//! Windows, parce qu'un texte n'a pas de répertoire contre lequel les
//! rendre relatifs ; c'est le fichier qui les porte relatifs à lui, avec
//! `/` pour séparateur (`io/paths.rs`, ADR 0005, « Les chemins »).
//! L'instantané de `tests`, sans média, est le contrat de la forme, et un
//! changement de la forme est un changement de schéma, avec sa migration
//! (`migrations.rs`). Relu : un
//! objet à la racine, puis la version, seule, avant de rien typer — un
//! fichier d'un schéma plus récent se refuse par sa version, pas par le
//! premier champ qu'on ne lui connaît pas, et un fichier d'avant le
//! premier schéma de même ; puis les types, depuis le texte, chaque
//! domaine rejouant ses règles, la timeline ses invariants, le glossaire
//! ses doublons, et un champ inconnu refusé (docs/INGENIERIE.md § 7).
//! Un fichier d'un schéma passé passe d'abord par la valeur brute, que la
//! chaîne des migrations amène au schéma courant depuis celui du fichier,
//! et c'est elle qui se type ; un fichier au schéma courant, jamais : le
//! texte refuse une clé en double à tout niveau et situe une faute à sa
//! ligne et sa colonne, ce qu'une valeur intermédiaire perdrait — et
//! c'est lui qui s'ouvre à chaque fois. L'ordre des clés et leur
//! indentation ne comptent pas à la lecture : un fichier écrit à la main
//! se lit.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::domain::{CURRENT_SCHEMA, FIRST_SCHEMA, Project};
use crate::error::Error;
use crate::migrations::{self, Migration};

use self::canonical::Canonical;

mod canonical;
#[cfg(test)]
mod tests;

/// Ce qui se lit d'un fichier avant tout le reste : sa version. Les autres
/// clés ne sont pas regardées ici, elles sont d'un schéma peut-être
/// inconnu.
#[derive(Deserialize)]
struct Header {
    schema_version: u32,
}

impl Project {
    /// Le projet en JSON canonique (ADR 0005) : deux espaces d'indentation,
    /// `schema_version` en première clé, les autres clés triées dans
    /// chaque objet, un saut de ligne final. Deux projets égaux donnent le
    /// même texte, quel que soit l'OS — sauf par les chemins de l'index,
    /// `MediaEntry::path` et `proxy`, écrits tels que l'index les tient
    /// (antislashs sous Windows) : un texte n'a pas de répertoire contre
    /// lequel les rendre relatifs, et c'est [`save`](crate::save) qui
    /// écrit le fichier avec les siens relatifs au sien.
    ///
    /// # Errors
    ///
    /// [`Error::Json`] si une valeur ne s'écrit pas en JSON ; aucune valeur
    /// du domaine n'est dans ce cas, hors un chemin de média qui n'est pas
    /// de l'UTF-8.
    pub fn to_json(&self) -> Result<String, Error> {
        write(self)
    }

    /// Relit un projet écrit par [`Project::to_json`], ou à la main dans
    /// la même forme, clés dans n'importe quel ordre — par ce logiciel ou
    /// par un plus ancien, un fichier d'un schéma passé étant migré
    /// jusqu'au courant avant d'être typé.
    ///
    /// # Errors
    ///
    /// [`Error::NotAnObject`] si la racine du texte n'est pas un objet ;
    /// [`Error::SchemaBeforeFirst`] si `schema_version` est en dessous de
    /// 1, [`Error::SchemaTooNew`] s'il dépasse [`CURRENT_SCHEMA`], l'un et
    /// l'autre avant toute autre lecture ; [`Error::Migration`] si le
    /// fichier n'a pas la forme du schéma qu'il annonce ; [`Error::Json`]
    /// si le texte n'est pas du JSON, s'il porte deux fois une clé, s'il
    /// manque un champ, s'il en porte un inconnu, ou si une règle d'un
    /// domaine refuse une valeur — situé à sa ligne et sa colonne quand le
    /// texte se type tel quel, c'est-à-dire sans migration à jouer.
    pub fn from_json(text: &str) -> Result<Self, Error> {
        read(text, migrations::CHAIN)
    }
}

/// L'écriture canonique de ce qu'on lui donne : [`Project::to_json`] passe
/// le projet tel qu'il est, la sauvegarde d'un fichier (`io/paths.rs`) son
/// miroir aux chemins relatifs au fichier. Ce qui s'écrit change, la forme
/// jamais.
///
/// # Errors
///
/// [`Error::Json`] si une valeur ne s'écrit pas en JSON.
pub(crate) fn write<T: Serialize>(project: &T) -> Result<String, Error> {
    let json = |source| Error::Json { source };
    // Par une valeur intermédiaire : c'est elle que `Canonical` trie, une
    // structure ne se réordonnant pas à l'écriture.
    let value = serde_json::to_value(project).map_err(json)?;
    let mut text = serde_json::to_string_pretty(&Canonical(&value)).map_err(json)?;
    text.push('\n');
    Ok(text)
}

/// La lecture, par la chaîne de migrations donnée et vers le type demandé :
/// [`Project::from_json`] passe [`migrations::CHAIN`] et type un
/// [`Project`], la timeline avec ses règles ; le chargement d'un fichier
/// (`io/load.rs`) passe la même chaîne et type son miroir, la timeline
/// sans elles, pour rapporter ce qu'elle viole au lieu de le refuser ; un
/// test passe sa propre chaîne pour la voir jouer, ou ne pas jouer, sur
/// un fichier. La racine, la version et la chaîne sont les mêmes pour
/// tous : c'est le type qui change ce que le texte devient.
///
/// Sans étape à jouer, le texte se type tel quel : serde y refuse une clé
/// en double à tout niveau et situe une faute à sa ligne et sa colonne,
/// deux choses qu'une valeur intermédiaire perd — la dernière clé gagne
/// sans un mot, et `from_value` ne compte ni lignes ni colonnes. Un
/// fichier d'un schéma passé les perd donc, le temps d'être migré ; il se
/// réécrit canonique à la première sauvegarde.
pub(crate) fn read<T: DeserializeOwned>(text: &str, chain: &[&dyn Migration]) -> Result<T, Error> {
    check_root_is_an_object(text)?;
    let json = |source| Error::Json { source };
    let header: Header = serde_json::from_str(text).map_err(json)?;
    check_schema(header.schema_version)?;
    if !migrations::pending(chain, header.schema_version) {
        return serde_json::from_str(text).map_err(json);
    }
    let value: Value = serde_json::from_str(text).map_err(json)?;
    let migrated = migrations::migrate(value, header.schema_version, chain)?;
    serde_json::from_value(migrated).map_err(json)
}

/// Les blancs que JSON admet avant sa première valeur (RFC 8259 § 2).
const JSON_WHITESPACE: [char; 4] = [' ', '\t', '\n', '\r'];

/// Un objet commence par `{` : le dire d'ici, plutôt que laisser serde
/// nommer la structure interne par laquelle il attendait la version — et
/// un tableau d'un entier passerait même pour elle. Un texte vide passe :
/// « EOF while parsing a value » dit mieux ce qu'il est.
fn check_root_is_an_object(text: &str) -> Result<(), Error> {
    match text.trim_start_matches(JSON_WHITESPACE).chars().next() {
        Some('{') | None => Ok(()),
        Some(_) => Err(Error::NotAnObject),
    }
}

/// Ce que ce logiciel lit : du premier schéma au sien. En dessous, rien
/// n'a jamais existé ; au-dessus, rien n'est encore connu — et typer l'un
/// ou l'autre comme le schéma courant le ferait passer pour tel.
///
/// Visible du crate : un fichier OTIO porte les blocs de ce logiciel dans
/// `metadata.svarog`, écrits sous ce même schéma, et leur version se juge par
/// cette règle-ci plutôt que par une seconde de son espèce (`otio/read/meta.rs`).
///
/// # Errors
///
/// [`Error::SchemaBeforeFirst`] en dessous du premier schéma,
/// [`Error::SchemaTooNew`] au-dessus de celui de ce logiciel.
pub(crate) fn check_schema(found: u32) -> Result<(), Error> {
    if found < FIRST_SCHEMA {
        return Err(Error::SchemaBeforeFirst { found });
    }
    if found > CURRENT_SCHEMA {
        return Err(Error::SchemaTooNew {
            found,
            supported: CURRENT_SCHEMA,
        });
    }
    Ok(())
}
