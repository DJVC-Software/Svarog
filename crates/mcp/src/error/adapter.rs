//! Les codes de refus de l'adaptateur lui-même, hors domaine (ADR 0007,
//! « Erreurs »).
//!
//! Un code est unique sur tout le serveur, tous domaines confondus, et ne
//! se réattribue pas. Les tables de domaine se gardent entre elles
//! (`error/media/tests.rs`) ; ce que rien ne gardait, c'est l'adaptateur
//! reprenant pour son propre refus le code d'une variante. Les deux refus
//! n'appellent pourtant pas la même correction : `media_unreadable` dit un
//! fichier source illisible, dont l'agent doit changer, et la vignette
//! perdue entre sa production et sa lecture se refait au prochain appel.
//!
//! Chaque code de l'adaptateur s'écrit donc ici, et [`CODES`] les porte
//! tous : c'est la seule liste que le garde-fou sache lire, et un code
//! neuf qui n'y entre pas n'est gardé par rien.

mod deadline;
mod edit;
mod generate;
mod mixdown;
mod preview;
mod recipe;
mod speech;
#[cfg(test)]
mod tests;
mod track;

pub(crate) use self::deadline::{TIMEOUT, timed_out};
pub(crate) use self::edit::{
    BATCH_FAILED, BATCH_TOO_LARGE, MISSING_MEDIA, MISSING_TRACK, NESTED_BATCH, SFX_UNAVAILABLE,
    STALE_CLIP, UNKNOWN_SFX, UNKNOWN_TRANSITION_SHAPE,
};
pub(crate) use self::generate::{
    EXAMPLE_UNSUPPORTED, GENERATION_FAILED, NO_GENERATOR, PROVIDER_UNCONFIRMED, PROVIDER_UNPLUGGED,
};
pub(crate) use self::mixdown::{INVALID_VARIANT, UNKNOWN_MUTE_TRACK, UNKNOWN_TITLE_PRESET};
pub(crate) use self::preview::{IMAGE_UNWRITABLE, INSTANT_OUTSIDE_MEDIA, THUMBNAIL_UNREADABLE};
pub(crate) use self::recipe::{GENERATOR_UNAVAILABLE, NOT_GENERATED};
pub(crate) use self::speech::{NO_SYNTHESIZER, NO_TRANSCRIBER, OFFLINE};
pub(crate) use self::track::{INVALID_TRACK_FILE, NO_TRACKED_SUBJECT, TRACK_OUT_OF_BOUNDS};

/// Des paramètres qui ne correspondent pas au schéma de l'outil
/// (`schema.rs`).
pub(crate) const INVALID_PARAMS: &str = "invalid_params";

/// Une chaîne qui n'est pas la forme décimale de l'identifiant d'une
/// entité.
pub(crate) const INVALID_ID: &str = "invalid_id";

/// Une cadence que la grammaire du domaine ne lit pas : pas une fraction,
/// cadence nulle, dénominateur nul.
///
/// Écrit ici et non en littéral chez l'outil qui le rend (SV-141) :
/// l'en-tête promet que [`CODES`] les porte tous, et un code hors de cette
/// liste n'est gardé contre aucune collision avec une table de domaine.
pub(crate) const INVALID_FRAME_RATE: &str = "invalid_frame_rate";

/// Une chaîne qui n'est ni « num/den » ni « HH:MM:SS.mmm », les deux
/// formes du temps de l'ADR 0007.
///
/// Écrit ici pour la même raison qu'`invalid_frame_rate` : l'en-tête promet
/// que [`CODES`] les porte tous, et le code vivait en littéral nu chez
/// l'outil qui le rend (`tools/time.rs`), donc hors des deux garde-fous.
pub(crate) const INVALID_TIME: &str = "invalid_time";

/// Une vitesse de synthèse que la grammaire du domaine ne lit pas — pas
/// une fraction, négative, dénominateur nul — ou nulle (SV-148) ; celle
/// d'un clip (`set_clip`, SV-272), mal écrite de même. Nulle, celle-là est
/// bien écrite et passe : le domaine la refuse en `zero_speed`.
///
/// Ni `invalid_time`, qui dit les deux formes d'un instant, ni
/// `invalid_frame_rate`, qui dit une cadence : l'agent corrigerait la
/// mauvaise chose. La forme lue est celle d'un `Ratio`, et le message du
/// domaine dit ce qui manque.
pub(crate) const INVALID_SPEED: &str = "invalid_speed";

/// Un volume de piste hors de `0` à `400` (SV-365).
pub(crate) const INVALID_VOLUME: &str = "invalid_volume";

/// Un curseur forgé, ou périmé parce que l'état a changé depuis.
pub(crate) const INVALID_CURSOR: &str = "invalid_cursor";

/// Une taille de page hors des bornes que l'outil déclare dans son schéma.
pub(crate) const INVALID_LIMIT: &str = "invalid_limit";

/// Deux paramètres que l'appel ne peut pas porter ensemble, et que le
/// schéma ne sait pas exclure l'un de l'autre.
///
/// Ce n'est pas `invalid_params`, dont l'ADR 0007 fixe la forme entière :
/// un `message` en « paramètres hors schéma : » suivi de la phrase de
/// `serde`, et `details` à `null` — c'est le refus du routeur, réécrit, et
/// `server/tests/calls.rs` le garde ainsi. Un refus posé par l'outil sous
/// le même code donnerait deux grammaires à l'agent qui a appris à lire la
/// première. L'ADR range ce cas ailleurs : ce que le schéma ne sait pas
/// exprimer est validé par l'outil, « qui refuse par son propre code ».
/// `details.parameter` nomme celui des deux qu'il faut retirer.
pub(crate) const EXCLUSIVE_PARAMS: &str = "exclusive_params";

/// L'objet d'une réponse au-delà des 64 Kio de l'ADR : un refus, jamais
/// une troncature.
pub(crate) const RESPONSE_TOO_LARGE: &str = "response_too_large";

/// Un `render_id` bien formé que la file de rendu ne connaît pas : jamais
/// soumis, ou terminé depuis assez longtemps pour avoir été oublié — les
/// deux sont indiscernables, et un redémarrage les rend tous inconnus.
///
/// Ce n'est pas `invalid_id`, que l'ADR 0007 réserve à la *forme* : un
/// identifiant bien écrit s'entendrait répondre « la forme décimale d'un
/// entier est attendue », et l'agent corrigerait une forme correcte. Ce
/// n'est pas non plus une variante du domaine : `render::Error` nomme ce
/// qui empêche de lancer un rendu ou de le mener à son terme, et un
/// identifiant inconnu n'est ni l'un ni l'autre.
pub(crate) const UNKNOWN_RENDER: &str = "unknown_render";

/// Le poste n'a pas de ffmpeg utilisable : aucun rendu ne peut commencer.
///
/// La détection des binaires a ses cinq causes, sans module d'exemplaires
/// ni table de codes, et le message de la première énumère les
/// répertoires du poste. Le refus nomme donc la cause en `details.reason`
/// (`render.rs`), et le reste va au journal.
pub(crate) const NO_FFMPEG: &str = "no_ffmpeg";

/// Un chemin qui ne tombe sous aucune racine autorisée (SV-164).
///
/// Un seul code et un seul message pour toutes les causes — hors racine,
/// ancêtre introuvable, lien qui sort, chemin réseau, forme relative, flux
/// de données alternatif. Deux refus distincts diraient à l'agent
/// lesquelles de ses causes sont vraies, et les codes d'erreur du système
/// distinguent à eux seuls trois états du disque : il suffirait d'en
/// laisser filtrer un. `details` ne porte que le nom du paramètre fautif.
///
/// **Ce que ce silence ne fait pas.** Le code reste un bit — « sous une
/// racine » ou non —, et un agent qui sonde apprend les préfixes autorisés
/// en quelques dizaines d'appels : la protection est la borne, pas le
/// secret. Le refus unique évite seulement de lui rendre la carte écrite,
/// et d'imprimer un chemin absolu hors racines dans le journal de son
/// client (ADR 0007).
pub(crate) const PATH_OUTSIDE_ROOTS: &str = "path_outside_roots";

/// Un `steps` de `timeline_undo` ou `timeline_redo` au-delà de ce que
/// l'historique porte dans ce sens (SV-154).
///
/// Ce n'est pas `invalid_limit`, que l'ADR 0007 range sous la pagination :
/// le plafond y est une borne du schéma, fixe et publiée, quand celui-ci
/// est l'état de l'historique, qui change à chaque écriture. Ce n'est pas
/// non plus `nothing_to_undo` ni `nothing_to_redo` : il y a quelque chose à
/// parcourir, en moindre nombre, et `details.available` dit lequel
/// redemander — là où les deux variantes du domaine sont des culs-de-sac.
pub(crate) const TOO_MANY_STEPS: &str = "too_many_steps";

/// Une chaîne qui n'est pas une étiquette de langue BCP 47 du
/// sous-ensemble que le domaine admet : `langue[-écriture][-région]`.
///
/// Écrit ici et non en littéral chez l'outil qui le rend, pour la même
/// raison qu'`invalid_frame_rate` : [`CODES`] les porte tous, et un code
/// hors de cette liste n'est gardé contre aucune collision avec une table
/// de domaine.
pub(crate) const INVALID_LANGUAGE: &str = "invalid_language";

/// Le texte `SubRip` d'un `subtitles_set` n'a été donné ni en clair ni par
/// un fichier.
///
/// Ce n'est pas `invalid_params` : le schéma ne sait pas exiger l'un *ou*
/// l'autre de deux champs facultatifs, et l'ADR 0007 veut que ce que
/// l'outil valide lui-même refuse par un code à lui. Ce n'est pas non plus
/// `exclusive_params`, qui dit l'inverse — deux paramètres de trop, non
/// zéro — et appelle la correction inverse.
pub(crate) const MISSING_SOURCE: &str = "missing_source";

/// Un `subtitles_set` en `burn_in` sans style.
///
/// Ce n'est pas `missing_source` : c'est un autre champ et une autre
/// correction. Aucun défaut n'est inventé — la police est celle que
/// fontconfig trouve sur le poste du serveur, et en nommer une d'office
/// ferait écrire le rendu dans une police que personne n'a choisie.
pub(crate) const MISSING_STYLE: &str = "missing_style";

/// Une étiquette de langue bien formée à laquelle le projet ouvert
/// n'attache aucun sous-titre.
///
/// Ce n'est pas `invalid_language`, que l'ADR 0007 réserve à la *forme* :
/// une étiquette bien écrite s'entendrait répondre qu'elle est mal écrite,
/// et l'agent corrigerait ce qui est juste. C'est le raisonnement
/// d'`unknown_render`, sur une autre famille.
pub(crate) const UNKNOWN_SUBTITLES: &str = "unknown_subtitles";

/// Un texte `SubRip` dont la réponse de `subtitles_get` ne tiendrait pas
/// sous le plafond de l'ADR 0007 : attaché, il ne ressortirait plus.
///
/// Ce n'est pas `response_too_large`, qui dit d'une **réponse formée**
/// qu'elle dépasse et dont la correction est d'en redemander moins : ici
/// rien n'est encore attaché, et la correction est de découper le texte à
/// la source. Ce n'est pas non plus `invalid_params` : `maxLength` compte
/// des caractères, le plafond des octets, et un texte qui respecte le
/// schéma publié peut tomber ici sans l'avoir violé.
pub(crate) const SUBTITLES_TOO_LARGE: &str = "subtitles_too_large";

/// Une piste attachée dont le fichier ne se lit plus : effacé, déplacé ou
/// devenu illisible depuis l'attache.
///
/// Ce n'est pas `unknown_subtitles` : la piste **est** à l'index, et dire
/// qu'elle n'y est pas ferait ré-attacher ce qui l'est déjà. Ce n'est pas
/// non plus l'`unreadable` du domaine du projet, dont le message nomme le
/// fichier : celui-ci est à un chemin dérivé que l'agent n'a jamais donné
/// et n'a pas à connaître (`tools/subtitles.rs`).
pub(crate) const UNREADABLE_SUBTITLES: &str = "unreadable_subtitles";

/// Une coordonnée de la position d'un calque que la grammaire du domaine
/// ne lit pas : pas une fraction, fraction négative, dénominateur nul
/// (SV-145).
///
/// Ce n'est pas `invalid_ratio`, que la table de `timeline` donne à la
/// seule forme mal écrite : le domaine lit la fraction par sa propre
/// désérialisation, qui rend sa phrase sans rendre sa variante, et trois
/// refus sous le code d'un seul diraient faux deux fois sur trois. C'est le
/// choix d'`invalid_frame_rate` : un code pour le paramètre, la phrase du
/// domaine pour dire lequel des trois. Une coordonnée au-delà de `1/1`,
/// elle, est bien écrite : le domaine la refuse en
/// `position_out_of_image`.
pub(crate) const INVALID_POSITION: &str = "invalid_position";

/// Un `update` de `text_layer_edit` qui ne nomme rien à changer (SV-145),
/// ou un `set_track` ou un `set_clip` de `timeline_edit` (SV-272).
///
/// Le schéma ne sait pas exiger « au moins un de ces champs » d'un objet
/// dont chacun est facultatif. Rendre un succès sans rien écrire dirait à
/// l'agent que son appel a porté, quand il a oublié le champ qu'il voulait
/// changer.
pub(crate) const EMPTY_UPDATE: &str = "empty_update";

/// Un autre projet est ouvert à la fin d'un appel qu'au début (SV-275) :
/// une autre session du serveur a fermé le premier et ouvert le second
/// pendant que l'appel attendait hors du verrou du projet.
///
/// Ce n'est pas `no_project` : un projet est ouvert, et l'agent qui
/// relirait l'état le trouverait. Ce qui manque, c'est le projet pour
/// lequel l'appel a travaillé ; écrire dans l'autre mettrait son travail
/// dans un projet qui ne l'a pas demandé.
pub(crate) const PROJECT_CHANGED: &str = "project_changed";

/// Tous les codes de l'adaptateur, dans l'ordre où ils sont écrits.
///
/// Le garde-fou est son seul lecteur : les outils nomment la constante
/// qu'ils refusent, pas la liste.
#[cfg(test)]
pub(crate) const CODES: [&str; 52] = [
    INVALID_PARAMS,
    INVALID_ID,
    INVALID_FRAME_RATE,
    INVALID_TIME,
    INVALID_SPEED,
    INVALID_VOLUME,
    INVALID_CURSOR,
    INVALID_LIMIT,
    EXCLUSIVE_PARAMS,
    RESPONSE_TOO_LARGE,
    THUMBNAIL_UNREADABLE,
    UNKNOWN_RENDER,
    NO_FFMPEG,
    PATH_OUTSIDE_ROOTS,
    TOO_MANY_STEPS,
    INVALID_LANGUAGE,
    MISSING_SOURCE,
    MISSING_STYLE,
    UNKNOWN_SUBTITLES,
    SUBTITLES_TOO_LARGE,
    UNREADABLE_SUBTITLES,
    INVALID_POSITION,
    EMPTY_UPDATE,
    NO_SYNTHESIZER,
    OFFLINE,
    NO_TRANSCRIBER,
    PROJECT_CHANGED,
    STALE_CLIP,
    INSTANT_OUTSIDE_MEDIA,
    IMAGE_UNWRITABLE,
    BATCH_FAILED,
    BATCH_TOO_LARGE,
    NESTED_BATCH,
    MISSING_TRACK,
    MISSING_MEDIA,
    UNKNOWN_SFX,
    UNKNOWN_TRANSITION_SHAPE,
    SFX_UNAVAILABLE,
    NO_GENERATOR,
    PROVIDER_UNPLUGGED,
    PROVIDER_UNCONFIRMED,
    EXAMPLE_UNSUPPORTED,
    GENERATION_FAILED,
    UNKNOWN_MUTE_TRACK,
    INVALID_VARIANT,
    TIMEOUT,
    UNKNOWN_TITLE_PRESET,
    INVALID_TRACK_FILE,
    TRACK_OUT_OF_BOUNDS,
    NO_TRACKED_SUBJECT,
    GENERATOR_UNAVAILABLE,
    NOT_GENERATED,
];
