//! Cache disque du crate (docs/INGENIERIE.md § 4.4 : un cache sans plafond
//! est refusé) : proxys, vignettes, bandes, formes d'onde, extraits audio,
//! tout va au même endroit, sous un plafond. La disposition sous la racine
//! — l'index `cache.json`, un dossier par empreinte, un fichier par clé —
//! est celle que [`DiskCache`] documente ; la forme des clés, `key.rs`.
//!
//! [`DiskCache::get_or_create`] rend le chemin d'une entrée présente, ou
//! la fait produire : le producteur reçoit un chemin provisoire — même
//! dossier, `.tmp` avant l'extension, pour que ffmpeg y lise encore son
//! muxeur — et le fichier n'est renommé sur son nom final, puis inscrit à
//! l'index, que s'il rend `Ok` (`disk.rs`). Un producteur qui échoue, un
//! délai dépassé, un moteur qui tombe : rien n'entre dans l'index, et le
//! provisoire est effacé quand il peut l'être — sinon à l'ouverture
//! suivante, qui balaie ce qu'un arrêt brutal a laissé (`sweep.rs`).
//! L'index est réécrit à chaque changement, lui aussi par provisoire et
//! renommage, et c'est lui qui fait foi : un fichier qu'il ne connaît pas
//! n'est ni compté ni servi ; une entrée dont le fichier a disparu sous
//! lui est traitée comme absente et reproduite. Un index qui ne se lit
//! plus — corrompu, ou d'une version que ce code ne lit pas — fait
//! repartir le cache vide, ses dossiers d'empreinte effacés, et le dit.
//!
//! Le plafond se tient par éviction du moins récemment demandé
//! (`index.rs`) : après chaque production, tant que la somme des octets
//! dépasse `max_bytes`, l'entrée au plus ancien accès est effacée — jamais
//! celle qu'on vient de produire, qui reste seule au-dessus du plafond si
//! elle le dépasse à elle seule. Un plafond abaissé entre deux lancements
//! s'applique à l'ouverture. Un dossier d'empreinte vidé par une éviction
//! ou un retrait ne reste pas.
//!
//! Un accès à une entrée présente réécrit l'index pour son ordre d'accès,
//! sans le synchroniser (`disk.rs`) : c'est le chemin de `preview_frame`
//! cache chaud (docs/INGENIERIE.md § 4.2), et ce qu'une coupure y perd
//! n'est qu'un accès. La production, l'éviction et le retrait, eux,
//! synchronisent.
//!
//! Chaque adaptateur sait écrire au chemin qu'on lui donne (`proxy.rs`,
//! `thumbnails.rs`, `ffmpeg_audio.rs` ; les pics d'une forme d'onde ont
//! leur forme écrite, `waveform/peaks.rs`) et c'est le service d'import
//! (`service.rs`) qui compose :
//! `cache.get_or_create(key, |path| port.write(entry, path))`, la clé
//! portant les paramètres de chacun ([`CacheCategory`]). Aucun adaptateur
//! ne nomme plus ses fichiers ni ne lit leur présence : un seul régime de
//! cache, sous plafond.
//!
//! `&mut self` : le cache ne se partage pas entre fils ; le service qui le
//! porte le garde derrière un verrou.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::domain::Error;

pub use self::key::{CacheCategory, CacheKey};

use self::disk::Durability;
use self::index::Index;

mod disk;
mod index;
mod key;
mod sweep;

/// L'index, sous la racine.
const INDEX_FILE: &str = "cache.json";

/// Fichiers produits sous une racine, sous un plafond d'octets.
///
/// # Clés et disposition
///
/// Tout ce qui se produit d'un média va au même endroit
/// (docs/INGENIERIE.md § 4.4) : le cache garde sous sa racine ce qu'une
/// [`CacheKey`] désigne — un média, par son empreinte, et une
/// [`CacheCategory`] avec les paramètres qui ont décidé du résultat. La
/// clé se lit comme le chemin du fichier sous la racine, et c'est ce texte
/// que l'index garde :
///
/// ```text
/// <racine>/
///   cache.json                      index : version, clé → octets, dernier accès
///   <empreinte>/proxy-540.mp4       Proxy { max_height }
///   <empreinte>/thumb.webp          Thumbnail { format }
///   <empreinte>/strip-4.webp        Strip { count, format }
///   <empreinte>/waveform-all-800.peaks   Waveform { range, buckets }
///   <empreinte>/audio-16000-1.wav   Audio { spec }
///   <empreinte>/strip-4.tmp.webp    en cours d'écriture : pas une entrée
/// ```
///
/// Deux demandes qui produiraient le même fichier ont la même clé, où que
/// soit la source et quel que soit son nom.
///
/// # Production, provisoire et éviction
///
/// [`DiskCache::get_or_create`] rend le fichier présent — marqué comme le
/// plus récemment demandé — ou le fait produire : le producteur écrit à un
/// chemin provisoire, `.tmp` avant l'extension, et le fichier n'est renommé
/// puis inscrit à l'index que s'il rend `Ok`, pour qu'un fichier partiel
/// n'entre jamais dans l'index. Au-delà du plafond, le moins récemment
/// demandé est évincé, jamais ce qu'on vient de produire ; [`CacheStats`]
/// dit ce qui reste. Chaque adaptateur sait écrire au chemin que le cache
/// lui donne — [`crate::ProxyMaker::write_proxy`],
/// [`crate::Thumbnailer::write_thumbnail`],
/// [`crate::FfmpegThumbnailer::write_strip`],
/// [`crate::FfmpegAudioExtractor::write_audio`], [`crate::write_peaks`] —
/// et c'est l'appelant qui compose :
/// `cache.get_or_create(key, |path| port.write(entry, path))`. Aucun
/// adaptateur ne nomme ses fichiers ni ne lit leur présence.
#[derive(Debug)]
pub struct DiskCache {
    root: PathBuf,
    max_bytes: u64,
    index: Index,
}

/// Ce que le cache contient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheStats {
    /// Nombre d'entrées.
    pub entries: usize,
    /// Somme de leurs octets.
    pub bytes: u64,
}

impl DiskCache {
    /// Le cache en `root`, créé s'il manque, sous `max_bytes` ; l'index
    /// est relu s'il existe, les provisoires d'un arrêt brutal balayés,
    /// et ce qui dépasse le plafond évincé. Un `cache.json` qui ne se lit
    /// pas, ou d'une version que ce code ne lit pas, n'est pas une
    /// erreur : le cache repart vide, ses dossiers d'empreinte sont
    /// effacés, et un avertissement le dit.
    ///
    /// # Errors
    ///
    /// [`Error::Unwritable`] si `root` ne se crée pas ou si l'index ne s'y
    /// écrit pas.
    pub fn new(root: PathBuf, max_bytes: u64) -> Result<Self, Error> {
        fs::create_dir_all(&root).map_err(|source| disk::unwritable(&root, source))?;
        let index = disk::load_index(&root.join(INDEX_FILE)).unwrap_or_else(|| {
            sweep::clear_entries(&root);
            Index::default()
        });
        sweep::temporaries(&root);
        let mut cache = Self {
            root,
            max_bytes,
            index,
        };
        cache.evict(None);
        cache.save(Durability::Synced)?;
        Ok(cache)
    }

    /// Le fichier de `key` : tel quel s'il est là, marqué comme le plus
    /// récent ; sinon écrit par `produce` au chemin provisoire qu'il
    /// reçoit, renommé, inscrit, et les entrées les moins récentes
    /// évincées jusqu'au plafond.
    ///
    /// # Errors
    ///
    /// Celle de `produce`, et le provisoire est effacé ;
    /// [`Error::Unwritable`] si `produce` rend `Ok` sans rien écrire, si
    /// le fichier ne se renomme pas, ou si l'index ne se réécrit pas.
    pub fn get_or_create(
        &mut self,
        key: CacheKey,
        produce: impl FnOnce(&Path) -> Result<(), Error>,
    ) -> Result<PathBuf, Error> {
        let name = key.to_string();
        let path = self.root.join(key.relative_path());
        if self.index.touch(&name) {
            if path.is_file() {
                tracing::debug!(entry = %name, "entrée présente, rien à produire");
                self.save(Durability::Unsynced)?;
                return Ok(path);
            }
            tracing::warn!(entry = %name, "fichier disparu sous l'index, entrée reproduite");
            self.index.remove(&name);
        }
        let bytes = produce_at(&self.root.join(key.temp_path()), &path, produce)?;
        self.index.insert(name.clone(), bytes);
        self.evict(Some(&name));
        self.save(Durability::Synced)?;
        Ok(path)
    }

    /// Efface le fichier de `key` et l'oublie. Le fichier est effacé même
    /// si l'index ne le connaissait pas — un reste d'un arrêt brutal.
    ///
    /// # Errors
    ///
    /// [`Error::Unwritable`] si le fichier ne s'efface pas, ou si l'index
    /// ne se réécrit pas ; l'entrée reste connue dans le premier cas.
    pub fn remove(&mut self, key: CacheKey) -> Result<(), Error> {
        let path = self.root.join(key.relative_path());
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(source) if source.kind() == io::ErrorKind::NotFound => {}
            Err(source) => return Err(disk::unwritable(&path, source)),
        }
        sweep::prune_parent(&path);
        if self.index.remove(&key.to_string()).is_some() {
            self.save(Durability::Synced)?;
        }
        Ok(())
    }

    /// Nombre d'entrées et somme de leurs octets, d'après l'index.
    #[must_use]
    pub fn stats(&self) -> CacheStats {
        self.index.stats()
    }

    /// Efface les entrées du moins récent au plus récent, `keep` mis à
    /// part, jusqu'à repasser sous le plafond. Un fichier qui résiste à
    /// l'effacement reste compté : le plafond est alors dépassé, et dit.
    fn evict(&mut self, keep: Option<&str>) {
        let mut bytes = self.index.stats().bytes;
        for victim in self.index.oldest_first_except(keep) {
            if bytes <= self.max_bytes {
                break;
            }
            // La clé est le chemin relatif avec `/`, que Windows lit aussi.
            let path = self.root.join(&victim);
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    tracing::warn!(entry = %victim, %error, "entrée non évincée");
                    continue;
                }
            }
            sweep::prune_parent(&path);
            if let Some(entry) = self.index.remove(&victim) {
                bytes = bytes.saturating_sub(entry.bytes);
                tracing::debug!(entry = %victim, bytes = entry.bytes, "entrée évincée");
            }
        }
    }

    fn save(&self, durability: Durability) -> Result<(), Error> {
        disk::save_index(&self.index, &self.root.join(INDEX_FILE), durability)
    }
}

/// Fait écrire `produce` en `temp`, puis en fait `target` ; les octets du
/// fichier. Le dossier de l'empreinte est créé s'il manque, et ne reste
/// pas vide si rien n'y entre.
fn produce_at(
    temp: &Path,
    target: &Path,
    produce: impl FnOnce(&Path) -> Result<(), Error>,
) -> Result<u64, Error> {
    if let Some(dir) = temp.parent() {
        fs::create_dir_all(dir).map_err(|source| disk::unwritable(dir, source))?;
    }
    let committed = produce(temp).and_then(|()| disk::commit(temp, target));
    if committed.is_err() {
        disk::discard(temp);
        sweep::prune_parent(temp);
    }
    committed
}
