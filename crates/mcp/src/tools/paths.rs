//! Le jugement d'un chemin à la frontière (docs/INGENIERIE.md § 7) : ce que
//! l'agent écrit est résolu, comparé aux racines déclarées, et refusé avant
//! tout accès **au chemin visé** s'il n'en préfixe aucune.
//!
//! La formulation compte. « Avant tout accès disque » — ce que § 7 et
//! l'ADR 0007 écrivent — n'est pas ce que le code tient : la résolution
//! (`roots/resolve.rs`) appelle `fs::canonicalize` sur le chemin reçu puis
//! sur ses ancêtres, et c'est un accès disque. Ce qu'elle tient, et qui est
//! la règle utile, c'est qu'aucune **ouverture** du chemin visé n'a lieu
//! avant le verdict : ni lecture, ni écriture, ni verrou, ni processus
//! lancé dessus.
//!
//! **Seule une forme absolue est jugée.** Une forme relative était
//! re-ancrée sur le répertoire courant du processus, que l'agent ne connaît
//! pas et que la description publiée ne nomme pas : le verdict devenait une
//! sonde de la position de ce répertoire, et `""` passait dès que le
//! répertoire courant était strictement sous une racine. Ce que le schéma
//! ne sait pas dire, l'outil le valide : la forme admise est absolue, et la
//! description publiée le dit.
//!
//! **Un seul refus, pour toutes les causes.** Hors racine, ancêtre
//! introuvable, lien qui sort, chemin réseau, forme relative, flux de
//! données alternatif : même code, même message, mêmes détails. Les codes
//! d'erreur du système distinguent trois états du disque — parent présent,
//! parent absent, accès refusé —, et en laisser filtrer un seul donnerait à
//! l'agent une carte du disque sans qu'il voie jamais une racine. Ce
//! qu'aucune formulation ne cache, et que le backlog dit en toutes lettres :
//! le code est un bit, et un agent qui sonde apprend les préfixes autorisés
//! en quelques dizaines d'appels. **La protection est la borne, pas le
//! secret** ; le refus muet évite seulement de lui offrir la carte écrite.
//!
//! **Une sortie a une porte à elle** ([`output`], SV-491) : elle admet en
//! plus le dossier provisoire du système, pour les images et rendus
//! d'essai d'un agent. Toute lecture — un import, une LUT, un projet, une
//! référence — passe par [`checked`], qui ne le regarde pas : écrire là ne
//! rend pas le fichier importable, à moins qu'il ne soit aussi sous une
//! racine.
//!
//! **Ce qui n'est pas jugé ici** : le cache des médias, le répertoire
//! provisoire d'un rendu et les binaires ffmpeg. Ce ne sont pas des chemins
//! de l'agent ; les y soumettre casserait le serveur dès que son cache est
//! ailleurs. Les chemins qu'un fichier de projet relu nomme, eux, **le
//! sont** depuis que `svarog_project` déclare son port `PathGuard` : c'est
//! `Roots` qui l'implémente, et une ouverture s'arrête avant toute sonde
//! quand le fichier nomme un média hors racines.

use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};

use rmcp::schemars::{self, Schema, SchemaGenerator};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::error::adapter::PATH_OUTSIDE_ROOTS;
use crate::error::{ToolError, tool_error};
use crate::roots::Roots;

// Ouvert au reste des outils pour `link_to` : la garde du dossier des
// voix (SV-148) s'éprouve sur la même jonction que celle des chemins.
#[cfg(test)]
pub(super) mod tests;

/// Ce que le schéma publie sous `format` pour un champ de chemin.
///
/// JSON Schema laisse `format` libre : la valeur n'impose rien à un client,
/// elle marque le champ. Le test de catalogue (`server/tests.rs`) s'en sert
/// pour qu'un chemin déclaré `String` ne puisse pas entrer sans passer par
/// cette porte.
const PATH_FORMAT: &str = "svarog-path";

/// Ce que le schéma publie sous `maxLength`.
///
/// La borne est publiée parce que le travail qu'un chemin coûte croît avec
/// le nombre de ses composants : la remontée d'ancêtres fait deux appels
/// système par niveau inexistant, sur un handler synchrone du routeur. Un
/// chemin de fichier tient très en dessous — `\\?\` lève `MAX_PATH` à
/// 32 767 unités UTF-16, mais aucun outil n'a besoin de cela —, et le
/// plafond de la remontée (`roots/resolve.rs`) borne l'autre moitié du
/// canal.
const PATH_MAX_LENGTH: u32 = 4_096;

/// Un chemin tel que l'agent l'a écrit, et rien de plus.
///
/// Aucun `Path` utilisable n'en sort sans passer par [`checked`], qui exige
/// les racines. Le texte brut n'en sort pas non plus : le `Debug` est écrit
/// à la main, parce que les quatre structures de paramètres qui portent un
/// `ToolPath` dérivent `Debug`, et qu'un `{:?}` sur l'une d'elles — au
/// journal de SV-165, par exemple — recopierait sinon le chemin reçu.
#[derive(Clone, Deserialize)]
#[serde(transparent)]
pub(crate) struct ToolPath(String);

impl From<&Path> for ToolPath {
    /// Un chemin que le serveur a lui-même écrit (un son généré, SV-472),
    /// jugé ensuite comme celui d'un agent.
    fn from(path: &Path) -> Self {
        Self(path.to_string_lossy().into_owned())
    }
}

impl fmt::Debug for ToolPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ToolPath(<chemin>)")
    }
}

/// Un chemin jugé sous une racine, dans **la forme que l'agent a donnée**.
///
/// Jamais la forme canonique : celle-ci est verbatim (`\\?\C:\…`), et la
/// transmettre au service la ferait écrire dans le fichier de projet, où
/// `project/io/paths.rs` ne trouverait plus de racine commune avec le
/// répertoire du projet — tous les chemins de médias deviendraient absolus,
/// et un projet copié avec ses médias cesserait de les retrouver. On
/// canonicalise pour juger, pas pour réécrire.
pub(crate) struct CheckedPath(PathBuf);

impl CheckedPath {
    /// Le chemin à passer au service.
    pub(crate) fn as_path(&self) -> &Path {
        &self.0
    }

    /// Le chemin, rendu au service qui le prend par valeur.
    pub(crate) fn into_path(self) -> PathBuf {
        self.0
    }
}

impl schemars::JsonSchema for ToolPath {
    // Inline : un `$ref` vers `$defs` coûterait à l'agent une indirection
    // pour un type qui n'est qu'une chaîne, et séparerait le `format` de la
    // description du champ, que le catalogue lit ensemble.
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "ToolPath".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::ToolPath").into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        let mut schema = Map::new();
        schema.insert("type".to_owned(), Value::String("string".to_owned()));
        schema.insert("format".to_owned(), Value::String(PATH_FORMAT.to_owned()));
        schema.insert("maxLength".to_owned(), Value::from(PATH_MAX_LENGTH));
        Schema::from(schema)
    }
}

/// Le chemin de `path`, jugé contre `roots`, sous le nom `parameter`.
///
/// # Errors
///
/// `path_outside_roots`, sans jamais distinguer la cause.
pub(crate) fn checked(
    path: &ToolPath,
    roots: &Roots,
    parameter: &'static str,
) -> Result<CheckedPath, ToolError> {
    let raw = Path::new(path.0.as_str());
    judged(raw, roots.admits(raw), parameter)
}

/// Le chemin d'une **sortie** — l'image de `preview`, le fichier d'un
/// rendu —, admis aussi sous le dossier provisoire du système (SV-491).
///
/// Une sortie seulement : ce que ce jugement admet, le serveur l'écrit et
/// ne le relit jamais. Le refus est celui de [`checked`], mot pour mot.
///
/// # Errors
///
/// `path_outside_roots`, sans jamais distinguer la cause.
pub(crate) fn output(
    path: &ToolPath,
    roots: &Roots,
    parameter: &'static str,
) -> Result<CheckedPath, ToolError> {
    let raw = Path::new(path.0.as_str());
    judged(raw, roots.admits_output(raw), parameter)
}

/// `raw` rendu jugé, ou le refus unique s'il n'est pas `admitted`.
fn judged(raw: &Path, admitted: bool, parameter: &'static str) -> Result<CheckedPath, ToolError> {
    if !admitted {
        // Le chemin refusé va au journal, en `debug`, sur stderr — jamais
        // sur stdout, qui est le transport : sans cette ligne, l'opérateur
        // qui a mal écrit un `--root` voit un agent échouer en boucle sans
        // rien pour le lui dire. Le refus rendu, lui, ne le recopie pas :
        // un chemin refusé est par définition un chemin absolu hors
        // racines, que l'ADR 0007 interdit dans un `message`, et il
        // finirait au journal du client.
        tracing::debug!(
            parameter,
            path = %raw.display(),
            "chemin refusé : hors des racines autorisées"
        );
        return Err(tool_error(
            PATH_OUTSIDE_ROOTS,
            format!("{parameter} : hors des racines autorisées"),
        )
        .with_details(json!({ "parameter": parameter })));
    }
    Ok(CheckedPath(raw.to_path_buf()))
}
