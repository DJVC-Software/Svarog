//! Persistance : format .svarog versionné, migrations, OTIO
//!
//! Voir `docs/INGENIERIE.md` et l'ADR 0005 : un [`Project`] assemble une
//! [`svarog_timeline::Timeline`], un [`svarog_media::MediaIndex`], un
//! [`svarog_speech::Glossary`] et des [`ProjectSettings`] sous une
//! [`ProjectMeta`] et une version de schéma, [`CURRENT_SCHEMA`], propre au
//! fichier et indépendante de celle du logiciel. [`Project::to_json`]
//! l'écrit en JSON canonique — deux espaces, `schema_version` en première
//! clé, les autres triées, un saut de ligne final — et
//! [`Project::from_json`] le relit en jugeant la version avant tout, un
//! fichier d'un schéma passé migré jusqu'au courant avant d'être typé, une
//! [`Error`] nommant ce qui l'empêche. Sur le disque, [`save`] l'écrit
//! sans jamais le laisser à moitié écrit — provisoire synchronisé,
//! renommage atomique, version précédente gardée en `.bak`, chemins de
//! médias relatifs à son répertoire — et [`load`] le relit en rendant,
//! dans un [`LoadReport`], le projet et tout ce que sa timeline viole, au
//! lieu de refuser la première faute. Un projet déplacé avec ses médias
//! les retrouve par ces chemins relatifs ; un média qui n'est plus là est
//! cherché dans les répertoires candidats par son nom puis par son
//! empreinte, et ce qui reste introuvable est un [`MissingMedia`]. Entre
//! deux
//! sauvegardes explicites, [`Autosave`] pose ce qui a été fait dans
//! `<nom>.autosave.svarog`, une fois par intervalle, et le chargement
//! signale celui qu'un plantage a laissé. [`ProjectLock`] réserve
//! l'ouverture à un seul processus, par un `<nom>.svarog.lock` que l'OS
//! rend à la mort de qui le tenait. [`to_otio`] l'exporte en OTIO, ce que
//! les éditeurs du marché lisent.
//!
//! [`ProjectService`] est le cas d'usage qui assemble tout cela : créer ou
//! ouvrir, éditer par l'[`Editor`](svarog_timeline::Editor), importer des
//! médias, sauvegarder, fermer. Le verrou est pris à l'ouverture et rendu
//! à la fermeture, la sauvegarde automatique suit chaque commande et
//! disparaît à chaque sauvegarde explicite, l'horloge du fichier se lit au
//! moment d'écrire, et le générateur d'identifiants du projet est celui de
//! sa timeline. Un projet ouvert n'est pas un [`Project`] — sa timeline
//! vit dans l'éditeur et son index dans le service des médias — mais des
//! [`ProjectParts`], que [`save`] et [`Autosave::record`] écrivent comme
//! un projet rassemblé.
//!
//! Ce que le chargement ouvre est borné par son appelant : [`PathGuard`]
//! est le port qu'il exige — docs/INGENIERIE.md § 7 range le fichier
//! `.svarog` parmi les entrées externes à valider à la frontière —, et un
//! média que l'appelant n'autorise pas refuse l'ouverture entière, avant
//! toute sonde. [`Anywhere`] est le garde de qui ne borne rien. L'import
//! OTIO (SV-117) exige un second port, [`MediaResolver`] : lui seul donne à
//! un fichier son identité dans l'index des médias, parce que lui seul tient
//! cet index ; un refus ([`Unresolved`]) laisse le clip sans autre média que
//! celui que le fichier nommait, et le rapport ne dit jamais pourquoi — un
//! texte OTIO n'est pas un oracle d'existence sur le disque de celui qui
//! sert. [`from_otio`] relit un tel texte en projet et rend, dans un
//! [`ImportReport`], tout ce que le fichier portait sans que le montage le
//! porte ([`Dropped`]) : ce que le format ne sait pas dire n'est jamais
//! deviné, et l'aller-retour n'est pas une identité — le générateur
//! d'identifiants, les régions, les groupes de liens, les dates du projet et
//! l'index des médias ne traversent pas l'OTIO.
//!
//! Le domaine expose aussi un exemplaire de chaque variante d'[`Error`],
//! `fixtures::errors`, et le double du port de résolution,
//! `fixtures::Resolutions`, derrière la feature `fixtures` : ce sur quoi la
//! table des codes du serveur MCP se prouve exhaustive (ADR 0007), et ce qui
//! rend un import éprouvable sans réseau.

mod domain;
mod error;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod format;
mod io;
mod migrations;
mod otio;
mod port;
#[cfg(feature = "schema")]
mod schema;
mod service;
mod subtitles;

pub use domain::{CURRENT_SCHEMA, Project, ProjectMeta, ProjectParts, ProjectSettings};
pub use error::Error;
pub use io::{
    Autosave, LoadReport, MissingMedia, ProjectLock, load, save, tidy_generated, tidy_nested,
};
pub use otio::{Dropped, DroppedKind, ImportReport, OtioDeps, from_otio, to_otio};
pub use port::{Anywhere, MediaResolver, PathGuard, Unresolved};
#[cfg(feature = "schema")]
pub use schema::schema_json;
pub use service::{NewProject, OpenReport, ProjectDeps, ProjectService, is_block_note};
pub use subtitles::{SubtitleMode, SubtitleStyle, SubtitleTrack};
// L'étiquette de langue est déjà exposée par les champs de
// [`ProjectSettings`] et par les clés de `Project::subtitles` : ne pas
// pouvoir la nommer serait un trou dans cette surface, pas une frontière.
// Un appelant du projet n'a donc pas à dépendre de `svarog-speech` pour
// lire ce que le projet lui rend.
pub use svarog_speech::LanguageTag;
