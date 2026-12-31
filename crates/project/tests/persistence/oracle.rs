//! Les trois oracles de la persistance, et pourquoi il en faut trois.
//!
//! [`shape`] compare la structure relue champ par champ. `Project` et
//! `Timeline` n'ont ni `Clone` ni `PartialEq` — la timeline porte le
//! générateur d'identifiants, dont deux exemplaires serviraient les mêmes
//! valeurs — donc l'oracle est ce comparateur-là, pas `==`.
//!
//! [`rewrite`] compare le texte, à l'octet. C'est le seul des trois qui voie
//! la base d'une fraction : mesuré, `Timecode::new(2, 1).rescale(48_000)`
//! est `96000/48000`, et `PartialEq for Timecode` compare par produits
//! croisés, donc cette valeur **est égale** à `Timecode::new(2, 1)`. Une
//! propriété énoncée sur la seule structure est aveugle à l'axe qui peut
//! casser ; une propriété énoncée sur le seul texte ne voit pas un champ
//! perdu qui s'écrit pareil dans les deux sens, comme `muted: false`. Aucun
//! des deux ne remplace l'autre.
//!
//! [`through_file`] traverse le disque. C'est le seul des trois qui emprunte
//! la porte `Unvalidated` de `load` : `Project::from_json` passe par
//! `Timeline::try_from`, la porte validante, et ne l'exerce jamais. Retirer
//! un champ de `Unvalidated` laisserait le texte point fixe et ne tomberait
//! qu'ici.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;
use svarog_media::MediaIndex;
use svarog_project::{
    Anywhere, Error, LanguageTag, Project, ProjectMeta, ProjectSettings, SubtitleTrack, load, save,
};
use svarog_speech::Glossary;
use svarog_timeline::{LinkGroup, Markers, Regions, TimelineSettings, Track, Violation};

use crate::TestResult;
use crate::forged;

/// Les clés de la racine du fichier, dans l'ordre où le texte canonique les
/// écrit. [`Shape`] en porte une par ligne.
const ROOT_KEYS: [&str; 7] = [
    "glossary",
    "media",
    "metadata",
    "schema_version",
    "settings",
    "subtitles",
    "timeline",
];

/// Les clés de la timeline. `index` ne s'écrit pas — il se reconstruit à la
/// relecture —, les six autres sont dans [`Shape`].
const TIMELINE_KEYS: [&str; 6] = ["ids", "links", "markers", "regions", "settings", "tracks"];

/// Tout ce qu'un projet porte, sous une forme qui se compare et s'affiche.
/// [`shape_compares_every_key_the_file_carries`] épingle les clés que le
/// **fichier** porte : un champ ajouté demain à `Project` ou à `Timeline`
/// rend cette épreuve rouge, et l'auteur doit alors reprendre `ROOT_KEYS`
/// ou `TIMELINE_KEYS`.
///
/// Ce qu'elle ne fait **pas**, et qu'il faut savoir : elle ne vérifie pas
/// que cette structure-ci couvre ces clés. Reprendre la seule liste et
/// oublier le champ ici rend l'épreuve verte et P1 aveugle au champ neuf.
/// Rust ne donne pas de réflexion sur les champs d'une structure, et
/// aucune épreuve de ce fichier ne peut donc tenir la correspondance :
/// c'est l'étape que l'auteur fait à la main quand l'épreuve rougit.
///
/// Les champs sont privés : ils n'existent que pour `PartialEq` et `Debug`,
/// c'est-à-dire pour l'assertion et pour ce qu'elle imprime en échouant.
#[derive(Debug, PartialEq)]
pub(crate) struct Shape {
    schema_version: u32,
    metadata: ProjectMeta,
    media: MediaIndex,
    glossary: Option<Glossary>,
    settings: ProjectSettings,
    /// L'index des sous-titres du schéma 2 (SV-147). Vide dans chaque cas
    /// engendré, comme `glossary` est `None` : P1 le compare, mais aucun
    /// tirage ne le remplit encore (SV-339).
    subtitles: BTreeMap<LanguageTag, SubtitleTrack>,
    timeline: TimelineSettings,
    tracks: Vec<Track>,
    markers: Markers,
    regions: Regions,
    links: Vec<LinkGroup>,
    /// Le générateur d'identifiants, sous son `Debug` : `IdGen` n'a ni
    /// `Clone` ni `PartialEq` — deux exemplaires serviraient les mêmes
    /// valeurs — et le domaine n'en donne pas de lecture seule.
    ///
    /// Ce champ mord, mesuré : `ids: IdGen::new()` à la place de
    /// `ids: stored.ids` dans `crates/timeline/src/timeline/serialize.rs` —
    /// le générateur perdu à la relecture validante — fait tomber P1, et
    /// l'arbre privé de ce seul champ la laisse **verte** sur la même
    /// mutation. P3 aussi reste verte : elle emprunte l'autre porte.
    ids: String,
}

/// Ce que le fichier a rendu après un aller-retour sur le disque.
pub(crate) struct Passage {
    /// Ce que la timeline relue viole, dans l'ordre de `Timeline::validate` :
    /// vide pour un fichier que `save` a écrit.
    pub(crate) violations: Vec<Violation>,
    /// Le texte canonique du projet relu.
    pub(crate) text: String,
}

/// La structure d'un projet, champ par champ.
///
/// Le prêt est mutable pour un seul champ : `Timeline::ids_mut` est la seule
/// porte vers le générateur, et seul son `Debug` est lu. Le lire dans le texte
/// ferait de cet oracle celui de [`rewrite`].
pub(crate) fn shape(project: &mut Project) -> Shape {
    Shape {
        ids: format!("{:?}", project.timeline.ids_mut()),
        schema_version: project.schema_version(),
        metadata: project.metadata.clone(),
        media: project.media.clone(),
        glossary: project.glossary.clone(),
        settings: project.settings.clone(),
        subtitles: project.subtitles.clone(),
        timeline: project.timeline.settings(),
        tracks: project.timeline.tracks().to_vec(),
        markers: project.timeline.markers().clone(),
        regions: project.timeline.regions().clone(),
        links: project.timeline.link_groups().cloned().collect(),
    }
}

/// Le texte relu puis réécrit. Un point fixe rend le même texte.
pub(crate) fn rewrite(text: &str) -> Result<String, Error> {
    Project::from_json(text)?.to_json()
}

/// Le projet écrit en `path`, relu, et rendu avec ce que la relecture a
/// trouvé à dire. `save` garde la version précédente en `.bak` : réutiliser
/// le même chemin d'un cas à l'autre exerce aussi ce chemin.
pub(crate) fn through_file(project: &Project, path: &Path) -> Result<Passage, Error> {
    save(project, path)?;
    let report = load(path, &[], &Anywhere)?;
    Ok(Passage {
        violations: report.violations,
        text: report.project.to_json()?,
    })
}

/// Les clés de l'objet, dans l'ordre du texte.
fn keys(value: &Value) -> Option<Vec<&str>> {
    Some(value.as_object()?.keys().map(String::as_str).collect())
}

/// [`Shape`] compare exactement les clés que le fichier porte, et cette liste
/// est écrite à la main : un champ ajouté à `Project` ou à `Timeline`
/// sortirait sinon de P1 en silence, `shape` se construisant champ par champ.
/// Un `let Project { .. } =` ne le rattraperait pas — les deux structures ont
/// des champs privés, et un crate de test n'en voit pas la forme.
#[test]
fn shape_compares_every_key_the_file_carries() -> TestResult {
    let canonical = forged::canonical()?;
    let root: Value = serde_json::from_str(&canonical)?;
    assert_eq!(
        keys(&root).ok_or("la racine n'est pas un objet")?,
        ROOT_KEYS
    );
    let timeline = root.get("timeline").ok_or("aucune timeline")?;
    assert_eq!(
        keys(timeline).ok_or("la timeline n'est pas un objet")?,
        TIMELINE_KEYS
    );
    Ok(())
}
