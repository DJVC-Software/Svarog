//! L'index des médias d'un projet : ce qu'un [`MediaId`] désigne.
//!
//! La timeline ne connaît un média que par son identifiant
//! ([`svarog_timeline::MediaRef`]) ; l'index fait le lien avec le chemin, la
//! description sondée et l'empreinte de contenu. C'est l'empreinte qui
//! identifie : deux fichiers de même contenu sont un seul média, sous un
//! seul identifiant, où qu'ils soient sur le disque, et un chemin ne se
//! remplace ([`MediaIndex::relink`]) que par un fichier qui a ce contenu.
//!
//! Ce fichier porte ce qui change l'index — importer, relier, réécrire ses
//! chemins, enregistrer un proxy, retirer — ; ce qui s'y lit est dans
//! `lookup.rs`. L'index ne
//! sait pas qui référence un média : retirer une entrée est une décision de
//! l'appelant (`service.rs`), qui la prend avec la liste des références.
//!
//! L'index se sérialise par `derive`, les entrées sous leur identifiant ; le
//! fichier qui le porte et son chargement appartiennent à `project`
//! (SV-110). La relecture ne revérifie rien : un index lu est pris tel
//! qu'écrit, et ce qui le contredit — un fichier déplacé, deux entrées d'un
//! même contenu — se rapporte au chargement du projet, pas ici.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use svarog_timeline::{IdGen, MediaId};

use crate::domain::MediaFingerprint;
use crate::domain::{Error, MediaInfo};
use crate::fingerprint::fingerprint;
use crate::generated::Generated;
use crate::port::Prober;
use crate::sequence;

pub use self::generated_entry::Produced;
pub use self::nested_entry::Nested;
pub use self::proxy_view::ProxyView;
pub(crate) use self::sequence_entry::count;

mod generated_entry;
mod lookup;
mod nested_entry;
mod presented;
mod proxy_view;
mod recalled;
mod reference;
mod renest;
mod sequence_entry;
mod steadied;
#[cfg(test)]
mod tests;

/// Les médias d'un projet, par identifiant.
///
/// Un média n'entre que par [`MediaIndex::import`], qui le sonde et
/// l'identifie ; un identifiant vient du générateur du projet
/// ([`IdGen`]), le même que celui de la timeline, et ne ressert jamais.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MediaIndex {
    entries: BTreeMap<MediaId, MediaEntry>,
    /// Cet index **présente au moins un média ailleurs** que là où il a
    /// été importé ([`MediaIndex::presented_by`]) : ses chemins ne sont
    /// plus ceux du projet, et ce qui les lit ouvre un autre fichier.
    ///
    /// Le drapeau voyage avec la donnée, et c'est tout son intérêt : un
    /// index présenté est autrement **indiscernable** d'un vrai — seul
    /// `path` bouge, l'empreinte reste celle de la source —, si bien que
    /// tenir un rendu final à l'écart des proxys reposait sur une
    /// visibilité de module et sur de la prose (SV-287). Cela repose
    /// maintenant sur le type : `RenderJob::new` refuse un index
    /// présenté, quel que soit l'appelant.
    ///
    /// Hors du fichier de projet : ce qui se sauvegarde est toujours
    /// l'index vrai, et un index relu n'a rien présenté.
    #[serde(skip)]
    presented: bool,
    /// Les médias générés (SV-512, ADR 0021) : la recette de chacun, sous
    /// son identifiant, qu'il ait déjà une entrée ou pas encore.
    ///
    /// Tu quand il est vide : l'index s'écrit aussi hors du fichier de
    /// projet (le cache de la fenêtre, les épreuves), où une table vide ne
    /// dirait rien. Le fichier de projet, lui, la porte à partir du
    /// schéma 3, que sa migration pose (`project/migrations/generated.rs`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    generated: BTreeMap<MediaId, Generated>,
    /// Les blocs imbriqués (SV-525, ADR 0023) : le contenu de chacun, sous
    /// son identifiant, qu'il ait déjà un fichier rendu ou pas encore.
    ///
    /// Tu quand il est vide, comme `generated` : un projet sans bloc
    /// s'écrit comme avant, et un projet d'avant se relit sans migration.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    nested: BTreeMap<MediaId, Nested>,
    /// Les analyses de stabilisation finies (SV-522), par média et force
    /// d'analyse : le fichier de `vidstabdetect` que le rendu lit.
    ///
    /// Hors du fichier de projet, comme `presented` : l'analyse vit dans
    /// le cache du projet, et qui rend la retrouve là, à chaque rendu
    /// (`steadied.rs`). Un index relu n'en connaît aucune.
    #[serde(skip)]
    steadied: BTreeMap<(MediaId, i32), String>,
}

/// Ce que l'index sait d'un média.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MediaEntry {
    /// Où le fichier a été vu pour la dernière fois : à l'import, ou au
    /// dernier [`MediaIndex::relink`].
    pub path: PathBuf,
    /// Identité du contenu ; c'est elle qui dit si un fichier est ce média.
    pub fingerprint: MediaFingerprint,
    /// Ce que la sonde a décrit à l'import.
    pub info: MediaInfo,
    /// Proxy de travail (SV-056), là où le cache l'a écrit ; `None` tant
    /// qu'il n'est pas généré, ou quand la source est assez petite pour
    /// s'en passer. Le cache peut l'avoir évincé depuis : qui lit une
    /// image le lui redemande (`service/lookup.rs`), ce chemin dit qu'il
    /// en existe un.
    pub proxy: Option<PathBuf>,
    /// Secondes écoulées depuis l'époque Unix (1970-01-01T00:00:00Z) au
    /// moment de l'import, sur l'horloge du système. Un entier, pas une
    /// date : le fichier de projet n'a pas de fuseau et le domaine n'a pas
    /// de dépendance calendaire ; qui affiche convertit.
    pub imported_at: u64,
}

impl MediaIndex {
    /// Sonde le fichier en `path`, l'identifie par son contenu et rend son
    /// identifiant.
    ///
    /// Un contenu déjà indexé — même empreinte — garde son identifiant, sa
    /// date d'import et son proxy, et prend ce chemin : l'importer d'ici,
    /// c'est dire qu'il est ici, et l'empreinte vient de le prouver comme
    /// [`MediaIndex::relink`] l'exigerait. Aucun identifiant n'est consommé.
    ///
    /// # Errors
    ///
    /// Celles de la sonde ([`Prober::probe`]) et de l'empreinte
    /// ([`fingerprint`]), puis [`Error::IdsExhausted`] si le générateur n'a
    /// plus d'identifiant : le média n'entre pas dans l'index.
    /// [`Error::Unsupported`] pour une suite d'images, motif ou dossier,
    /// que seul [`crate::MediaService::import_sequence`] sait cadencer.
    pub fn import(
        &mut self,
        prober: &(impl Prober + ?Sized),
        ids: &mut IdGen,
        path: &Path,
    ) -> Result<MediaId, Error> {
        if sequence::is_sequence(path) {
            return Err(Error::Unsupported {
                path: path.to_path_buf(),
                reason: "une suite d'images s'importe avec sa cadence".to_owned(),
            });
        }
        let info = prober.probe(path)?;
        let print = fingerprint(path, info.duration)?;
        self.admit(ids, path, (info, print))
    }

    /// Donne au média `id` le chemin `path`, si le fichier qui s'y trouve a
    /// son contenu.
    ///
    /// L'empreinte se recalcule avec la durée sondée à l'import, sans
    /// nouvelle sonde : ce sont la taille et les deux bouts qui jugent, avec
    /// l'angle mort documenté par [`fingerprint`]. Le proxy reste valable,
    /// le contenu n'a pas changé.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas `id` ; celles de
    /// [`fingerprint`] si `path` ne se lit pas ;
    /// [`Error::FingerprintMismatch`] si le fichier n'a pas le contenu du
    /// média. L'entrée ne change pas dans les trois cas.
    pub fn relink(&mut self, id: MediaId, path: &Path) -> Result<(), Error> {
        let entry = self
            .entries
            .get_mut(&id)
            .ok_or(Error::UnknownMedia { id })?;
        let (path, found) = sequence_entry::identify(path, entry)?;
        if found != entry.fingerprint {
            return Err(Error::FingerprintMismatch {
                id,
                path,
                expected: Box::new(entry.fingerprint),
                found: Box::new(found),
            });
        }
        entry.path = path;
        Ok(())
    }

    /// Réécrit par `f` le chemin de chaque média et celui de son proxy,
    /// sans rien vérifier.
    ///
    /// C'est l'écriture d'un chemin qui change, jamais le fichier qu'il
    /// désigne : le fichier de projet porte les siens relatifs à son
    /// répertoire quand ils peuvent l'être (ADR 0005), sa sauvegarde les
    /// rend relatifs et son chargement les résout (SV-113). Donner à un
    /// média un *autre* fichier reste [`MediaIndex::relink`], qui en exige
    /// le contenu.
    pub fn rewrite_paths(&mut self, mut f: impl FnMut(&Path) -> PathBuf) {
        for entry in self.entries.values_mut() {
            entry.path = f(&entry.path);
            if let Some(proxy) = &mut entry.proxy {
                let rewritten = f(proxy);
                *proxy = rewritten;
            }
        }
    }

    /// Enregistre `path` comme proxy du média `id`, tel que le générateur
    /// (`proxy.rs`) l'a rendu. L'index ne vérifie rien : c'est le chemin
    /// d'un fichier qu'il vient d'écrire, sous le nom de l'empreinte.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas `id`.
    pub fn set_proxy(&mut self, id: MediaId, path: PathBuf) -> Result<(), Error> {
        let entry = self
            .entries
            .get_mut(&id)
            .ok_or(Error::UnknownMedia { id })?;
        entry.proxy = Some(path);
        Ok(())
    }

    /// Oublie le média `id` et rend ce que l'index en savait. L'identifiant
    /// ne ressert jamais : le générateur ne recule pas. Le proxy et les
    /// vignettes restent dans le cache, qui les évincera à son rythme —
    /// un autre projet du même poste peut porter le même contenu.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas `id`.
    pub fn remove(&mut self, id: MediaId) -> Result<MediaEntry, Error> {
        let entry = self.entries.remove(&id).ok_or(Error::UnknownMedia { id })?;
        self.generated.remove(&id);
        self.nested.remove(&id);
        Ok(entry)
    }
}

/// Secondes depuis l'époque Unix, sur l'horloge du système. Une horloge
/// réglée avant 1970 rend `0` : c'est une horloge cassée, pas une raison de
/// refuser un import.
fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}
