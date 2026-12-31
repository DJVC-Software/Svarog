//! Les ports que le chargement d'un projet et l'import OTIO exigent de leur
//! appelant : ce qu'ils ont le droit d'ouvrir, et qui donne une identité au
//! fichier qu'un montage nomme.
//!
//! docs/INGENIERIE.md § 7 range le fichier `.svarog` parmi les entrées
//! externes à valider à la frontière, au même titre qu'un appel d'outil MCP
//! ou une commande CLI, et un texte OTIO (SV-117) est du même bois. Les
//! chemins de médias qu'un fichier nomme ne viennent pas de l'appel en
//! cours : ils viennent du fichier, et un fichier déposé sous une racine
//! autorisée peut en nommer n'importe lequel. Sans [`PathGuard`], un seul
//! appel borné suffirait à faire sonder, lire, décoder et muxer au serveur
//! des fichiers que rien ne borne.
//!
//! L'interface appartient à l'appelant : elle est déclarée ici, par le
//! domaine qui l'exige, et implémentée dehors — par les racines du serveur
//! MCP, et par [`Anywhere`] pour la CLI, qui n'en déclare aucune parce
//! qu'elle travaille déjà sous le compte de qui la lance.

use std::path::Path;

use svarog_timeline::MediaId;

/// Ce que l'appelant autorise le chargement d'un projet à ouvrir.
pub trait PathGuard: Send + Sync {
    /// Vrai si le chemin `path`, tel que l'index le porte après résolution
    /// contre le répertoire du projet, peut être sondé, lu et donné aux
    /// processus du montage.
    fn allows(&self, path: &Path) -> bool;
}

/// Le garde d'un appelant qui ne borne rien.
#[derive(Debug, Clone, Copy, Default)]
pub struct Anywhere;

impl PathGuard for Anywhere {
    fn allows(&self, path: &Path) -> bool {
        let _ = path;
        true
    }
}

/// Ce qui donne à un fichier son identité dans l'index des médias, pour
/// l'import OTIO.
///
/// **Le port ne voit jamais une URL.** Un `target_url` est du texte venu
/// d'ailleurs : ce qu'il désigne — une machine distante, un chemin qui
/// remonte d'un répertoire, des octets qui ne sont pas de l'UTF-8 — se juge
/// dans l'import (`otio/read/url.rs`), et [`PathGuard`] tranche avant que ce
/// port ne voie quoi que ce soit. Ce qui arrive ici est un chemin absolu que
/// l'appelant a déjà autorisé.
///
/// **L'import n'écrit pas dans l'index ; le port le fait s'il le veut.** Le
/// seul geste qui y crée une entrée est
/// [`MediaIndex::import`](svarog_media::MediaIndex::import) — empreinte du
/// contenu, entrée neuve si ce contenu est nouveau, identifiant déjà servi
/// sinon —, et il appartient à qui tient l'index et le générateur
/// d'identifiants du projet. Un appelant qui ne veut rien y ajouter répond
/// [`Unresolved::IndexClosed`], et l'import le traite comme un média qui
/// n'est pas là.
///
/// Ni `Send` ni `Sync`, là où [`PathGuard`] est les deux : un résolveur vit
/// le temps d'un import, emprunté à l'appelant, quand un garde vit aussi
/// longtemps que le service qui le déclare.
pub trait MediaResolver {
    /// L'identifiant du média dont le contenu est en `path`, dans l'index de
    /// l'appelant : celui qu'il porte déjà si ce contenu y est, un neuf
    /// sinon.
    ///
    /// # Errors
    ///
    /// [`Unresolved`], dont l'import ne garde que le fait : ses quatre
    /// raisons donnent la même entrée de rapport.
    fn resolve(&mut self, path: &Path) -> Result<MediaId, Unresolved>;
}

/// Pourquoi l'appelant ne donne pas d'identité au chemin qu'on lui présente.
///
/// **Aucune de ces raisons n'entre dans le rapport d'import**, et c'est la
/// règle de [`Error::MediaOutsideBounds`](crate::Error::MediaOutsideBounds)
/// appliquée à ce qui est *dans* les bornes : distinguer « pas de fichier »
/// de « fichier illisible » ferait d'un texte OTIO un oracle d'existence sur
/// le disque de celui qui sert. Elles sont ici pour l'appelant, qui les
/// prononce et qui, lui, sait déjà ce que porte son disque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unresolved {
    /// Aucun fichier à ce chemin.
    Missing,
    /// Un fichier est là et il ne se lit pas : droits, support absent,
    /// contenu qu'aucune sonde ne décrit.
    Unreadable,
    /// Le fichier se lit, et son contenu n'est pas celui que l'appelant
    /// attendait de ce chemin — l'empreinte d'une entrée de l'index ne le
    /// reconnaît pas
    /// ([`MediaIndex::relink`](svarog_media::MediaIndex::relink)).
    OtherContent,
    /// L'appelant n'ajoute rien à son index : ce contenu n'y est pas, et il
    /// ne l'y met pas.
    IndexClosed,
}
