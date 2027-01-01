//! Le fichier `.svarog` sur le disque : l'écrire sans jamais le laisser à
//! moitié écrit, le relire en rapportant ce qu'il viole.
//!
//! Une coupure pendant l'écriture ne laisse jamais un projet corrompu
//! (SV-112). Le fichier ne s'écrit pas en place : le JSON canonique de
//! [`Project::to_json`](crate::Project::to_json) va dans un provisoire à
//! côté de lui, `<nom>.svarog.tmp`, synchronisé sur le disque, puis le
//! fichier précédent devient `<nom>.svarog.bak` et le provisoire prend son
//! nom par un renommage, atomique sur les systèmes de fichiers visés
//! (`save.rs`). Le nom final désigne l'ancien contenu ou le nouveau, jamais
//! un mélange ; un processus qui tombe pendant l'écriture laisse un
//! provisoire que le chargement ne prend pas pour le projet. La sauvegarde
//! est la dernière version, une seule, sœur du fichier et nommée par lui,
//! comme l'ADR 0005 le prévoit ; jamais dans `<nom>.svarog.d/`.
//!
//! La relecture (`load.rs`) lit le fichier, le juge et le migre comme
//! [`Project::from_json`](crate::Project::from_json) — racine, version,
//! chaîne des migrations, typage —, à une différence près : la timeline
//! entre sans ses règles ([`svarog_timeline::Unvalidated`]) et
//! [`Timeline::validate`](svarog_timeline::Timeline::validate) nomme
//! ensuite tout ce qu'elle viole, rendu avec le projet dans un
//! [`LoadReport`], jamais caché : c'est l'appelant qui décide — réparer,
//! montrer, refuser. Ce que la structure ne peut pas porter — un
//! identifiant porté deux fois, un champ inconnu, un schéma trop récent —
//! reste un refus, comme en JSON.
//!
//! Entre deux sauvegardes explicites, [`Autosave`] (`autosave.rs`) pose ce
//! qu'un agent a fait dans un troisième frère, `<nom>.autosave.svarog`,
//! une fois par intervalle écoulé et pas à chaque commande ; une
//! sauvegarde explicite l'efface. Ce que le chargement en dit tient dans
//! [`LoadReport::autosave_available`] : un fichier écrit après le projet
//! est ce qu'un plantage a laissé.
//!
//! Un projet déplacé retrouve ses médias (`paths.rs`, `relink.rs`) : le
//! fichier porte ses chemins relatifs à son répertoire quand ils peuvent
//! l'être — absolus sinon, faute de racine commune —, avec `/` pour
//! séparateur quel que soit l'OS qui écrit (ADR 0005, « Les chemins »).
//! Le chargement les résout contre le répertoire du fichier, puis cherche
//! chaque média qui n'y est plus dans les répertoires candidats — celui
//! du projet, son `media/`, ceux que l'appelant déclare — par son nom
//! d'abord, par son empreinte ensuite ; un média renommé mais de même
//! contenu est ainsi retrouvé. Ce qui reste introuvable est nommé dans
//! [`LoadReport::missing`], avec les répertoires fouillés, et n'empêche
//! pas l'ouverture.
//!
//! Un projet ouvert l'est par un seul processus (`lock.rs`) :
//! [`ProjectLock`] tient `<nom>.svarog.lock`, frère du fichier et nommé
//! par lui, tant que la valeur vit, et l'OS le rend à sa chute comme à la
//! mort du processus — un verrou laissé par un mort est donc repris, et
//! cette reprise-là se journalise. Un deuxième processus est refusé par
//! [`Error::Locked`](crate::Error::Locked), qui nomme le tenant que le
//! fichier déclare. Ni [`save`] ni [`load`] ne le prennent : le verrou
//! couvre l'ouverture d'un projet, pas une écriture, et c'est le service
//! (SV-119) qui l'ouvre et le ferme.

mod autosave;
mod load;
mod lock;
mod paths;
mod relink;
mod save;
mod tidy;
// Le répertoire frère `<nom>.svarog.d/` : les seuls chemins que le fichier
// ne porte pas, parce qu'ils se dérivent du sien (ADR 0005).
pub(crate) mod sibling;

#[cfg(test)]
mod tests;

pub use self::autosave::Autosave;
pub use self::load::{LoadReport, load};
pub use self::lock::ProjectLock;
pub use self::relink::MissingMedia;
pub use self::save::save;
pub use self::tidy::{tidy_generated, tidy_nested};
