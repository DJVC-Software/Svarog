//! Règles du domaine parole et leur violation (docs/INGENIERIE.md § 2.4).

use std::path::PathBuf;
use std::time::Duration;

use svarog_timeline::{Ratio, TimeRange, Timecode};

use crate::port::ModelSize;
use crate::voice::Provider;

/// Règle violée par une valeur du domaine parole, ou par un moteur.
///
/// Les règles des modèles de transcription et de synthèse viennent en
/// premier. Les variantes qu'un adaptateur traduit depuis son moteur
/// arrivent avec lui : celles d'un service distant (SV-100) nomment le
/// [`Provider`] et ne portent jamais sa clé — pas même celle que le
/// câblage n'a pas trouvée (SV-102) ; celles de l'ajustement de
/// durée (SV-103) nomment le fichier, ou les deux durées quand c'est leur
/// rapport qui ne se calcule pas ; celles du magasin de modèles (SV-095)
/// nomment la [`ModelSize`] et, selon la règle, le chemin, les deux sommes
/// ou l'hôte refusé ; celles de whisper (SV-096), le fichier transcrit ;
/// celles de l'alignement (SV-104), la transcription vide ou le mot
/// qu'elles ne placent pas.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Une étiquette de langue est `langue[-Écriture][-RÉGION]` (BCP 47,
    /// sous-ensemble de `language.rs`) : rien d'autre n'est deviné.
    #[error("« {text} » n'est pas une étiquette de langue")]
    InvalidLanguageTag {
        /// Texte refusé, tel que reçu.
        text: String,
    },
    /// Un fichier SRT relu est fait de sous-titres : un numéro, un
    /// horodatage `HH:MM:SS,mmm --> HH:MM:SS,mmm` dont la fin suit le début,
    /// du texte, une ligne vide. La première ligne qui s'en écarte est
    /// nommée, comme un éditeur la compte.
    #[error("sous-titres, ligne {line} : {reason}")]
    SubtitleSyntax {
        /// Numéro de la ligne fautive, à partir de 1.
        line: usize,
        /// Ce qui était attendu à cette ligne.
        reason: String,
    },
    /// Un mot est dit pendant son segment : son intervalle tient dans celui
    /// du segment, bornes comprises.
    #[error("mot « {text} » {word:?} hors du segment {segment:?}")]
    WordOutsideSegment {
        /// Mot refusé.
        text: String,
        /// Intervalle du mot.
        word: TimeRange,
        /// Intervalle du segment qui devait le contenir.
        segment: TimeRange,
    },
    /// Une confiance est une probabilité : au plus `1`.
    #[error("confiance {value:?} supérieure à 1")]
    ConfidenceAboveOne {
        /// Rapport refusé.
        value: Ratio,
    },
    /// Un texte à synthétiser dit quelque chose : rien, ou rien que des
    /// blancs, n'est pas une requête.
    #[error("texte à synthétiser vide")]
    EmptyText,
    /// Un texte à synthétiser tient dans une requête : au plus `max`
    /// caractères. Au-delà, l'appelant découpe aux phrases, pas le moteur au
    /// hasard.
    #[error("texte à synthétiser de {len} caractères, au plus {max}")]
    TextTooLong {
        /// Nombre de caractères reçus.
        len: usize,
        /// Nombre de caractères admis.
        max: usize,
    },
    /// Seul le serbe s'écrit dans deux alphabets : une transcription dans
    /// une autre langue n'a pas d'autre écriture à prendre.
    #[error("« {language} » n'est pas du serbe : rien à translittérer")]
    NotSerbian {
        /// Étiquette de la transcription refusée.
        language: String,
    },
    /// Un texte du glossaire dit quelque chose : une `source` vide ne se
    /// reconnaît nulle part, une `target` ou une `pronunciation` vide
    /// effacerait le terme.
    #[error("entrée {index} du glossaire : `{field}` vide")]
    BlankGlossaryField {
        /// Rang de l'entrée refusée, à partir de 1, dans l'ordre du fichier.
        index: usize,
        /// Le champ vide ou fait de blancs : `source`, `target` ou
        /// `pronunciation`.
        field: &'static str,
    },
    /// Un texte du glossaire se lit entre frontières de mots : bordé d'un
    /// blanc, il ne se lirait jamais, ou avalerait l'espace voisin en
    /// synthèse.
    #[error("entrée {index} du glossaire : `{field}` bordé de blancs")]
    PaddedGlossaryField {
        /// Rang de l'entrée refusée, à partir de 1, dans l'ordre du fichier.
        index: usize,
        /// Le champ bordé de blancs : `source`, `target` ou
        /// `pronunciation`.
        field: &'static str,
    },
    /// Un terme n'a qu'une entrée de glossaire : deux `source` égales sans
    /// égard à la casse se disputeraient la même occurrence.
    #[error("terme « {term} » en double dans le glossaire")]
    DuplicateGlossaryEntry {
        /// La `source` de la seconde entrée, telle qu'elle est écrite.
        /// (`term`, parce que `source` nomme la cause d'une erreur.)
        term: String,
    },
    /// Un service distant reçoit la clé d'API qu'il exige. Le câblage la
    /// lit dans l'environnement et nulle part ailleurs
    /// (docs/INGENIERIE.md § 7) : absente, l'erreur nomme la variable où
    /// elle est attendue, jamais une valeur.
    #[error("{provider:?} : clé d'API absente de {variable}")]
    MissingCredential {
        /// Service dont la clé manque.
        provider: Provider,
        /// Variable d'environnement où le câblage l'attend.
        variable: &'static str,
    },
    /// Un service distant accepte la clé d'API qu'on lui présente. La clé
    /// n'est ni ici ni dans le journal : seul le refus l'est.
    #[error("{provider:?} : clé d'API refusée")]
    Unauthorized {
        /// Service qui a refusé.
        provider: Provider,
    },
    /// Un service qui limite le débit finit par répondre : l'adaptateur
    /// attend ce que `Retry-After` demande et réessaie, `attempts` fois en
    /// tout, avant d'abandonner.
    #[error("{provider:?} : débit limité, {attempts} essais sans réponse")]
    RateLimited {
        /// Service qui a limité.
        provider: Provider,
        /// Requêtes envoyées, toutes refusées.
        attempts: u32,
    },
    /// Un service répond dans le délai de l'adaptateur.
    #[error("{provider:?} : pas de réponse en {timeout:?}")]
    Timeout {
        /// Service qui n'a pas répondu.
        provider: Provider,
        /// Délai accordé.
        timeout: Duration,
    },
    /// Un service se joint : résolution du nom, connexion, TLS.
    #[error("{provider:?} injoignable : {detail}")]
    Unreachable {
        /// Service visé.
        provider: Provider,
        /// Ce que la couche réseau en dit, sans la clé.
        detail: String,
    },
    /// Un service a refusé la requête, avec son statut HTTP et ce qu'il en
    /// dit : voix inconnue, texte refusé, panne de son côté.
    #[error("{provider:?} : HTTP {status}, {detail}")]
    ServiceRefused {
        /// Service qui a refusé.
        provider: Provider,
        /// Statut HTTP de la réponse.
        status: u16,
        /// Message du service, borné.
        detail: String,
    },
    /// Une réponse tient sous le plafond de l'adaptateur : au-delà, elle
    /// est abandonnée avant de remplir la mémoire.
    #[error("{provider:?} : réponse de plus de {max} octets")]
    ResponseTooLarge {
        /// Service qui a répondu.
        provider: Provider,
        /// Octets admis.
        max: u64,
    },
    /// Une réponse a la forme que le service documente : un catalogue JSON,
    /// un flux MP3.
    #[error("{provider:?} : réponse inattendue, {detail}")]
    UnexpectedResponse {
        /// Service qui a répondu.
        provider: Provider,
        /// Ce qui n'a pas la forme attendue.
        detail: String,
    },
    /// Le fichier qu'un adaptateur pose — synthèse rendue, modèle
    /// téléchargé et son marqueur — s'écrit là où il le pose.
    #[error("écrire {} : {detail}", path.display())]
    OutputUnwritable {
        /// Fichier visé.
        path: PathBuf,
        /// Détail du système.
        detail: String,
    },
    /// Un modèle de transcription est dans le magasin, ou se télécharge :
    /// hors ligne, ou sans le réseau compilé, un modèle absent le reste.
    #[error("modèle {size:?} absent : {}", path.display())]
    ModelMissing {
        /// Modèle demandé.
        size: ModelSize,
        /// Où le magasin l'attendait.
        path: PathBuf,
    },
    /// Un modèle téléchargé est celui que la table du magasin décrit : sa
    /// somme SHA-256 est celle attendue. Ce qui s'en écarte est effacé,
    /// rien n'atteint le nom final.
    #[error("modèle {size:?} : SHA-256 {found}, attendu {expected}")]
    ChecksumMismatch {
        /// Modèle demandé.
        size: ModelSize,
        /// Somme de la table, en hexadécimal.
        expected: String,
        /// Somme calculée, en hexadécimal.
        found: String,
    },
    /// Un fichier déjà dans le magasin sous le nom d'un modèle en a la
    /// somme. Sinon le magasin, qui ne l'a pas écrit, le laisse et ne le
    /// relit qu'à la demande suivante : il est à retirer à la main pour
    /// que le modèle se télécharge.
    #[error(
        "modèle {size:?} : {} a la somme SHA-256 {found}, attendu {expected} ; laissé en place, à retirer à la main",
        path.display()
    )]
    ModelRejected {
        /// Modèle demandé.
        size: ModelSize,
        /// Fichier laissé en place.
        path: PathBuf,
        /// Somme de la table, en hexadécimal.
        expected: String,
        /// Somme calculée, en hexadécimal.
        found: String,
    },
    /// Un téléchargement ne suit une redirection que vers les domaines
    /// fixés (docs/INGENIERIE.md § 7) : ailleurs, il s'arrête avant de
    /// s'y connecter.
    #[error("redirection vers « {host} » refusée")]
    RedirectRefused {
        /// Hôte de la redirection refusée, tel que l'URL le porte.
        host: String,
    },
    /// Un modèle se télécharge depuis l'hôte fixé, dans les délais, à la
    /// taille que la table annonce : ce que le réseau ou le serveur ont
    /// répondu d'autre est dans `detail`.
    #[error("télécharger le modèle {size:?} : {detail}")]
    ModelDownloadFailed {
        /// Modèle demandé.
        size: ModelSize,
        /// Ce que le réseau ou le serveur en dit.
        detail: String,
    },
    /// Un modèle déjà dans le magasin se lit : pour sa taille, et pour sa
    /// somme quand rien ne dit encore qu'elle a été vérifiée.
    #[error("lire le modèle {} : {detail}", path.display())]
    ModelUnreadable {
        /// Fichier visé.
        path: PathBuf,
        /// Détail du système.
        detail: String,
    },
    /// Un fichier audio se lit dans la forme que l'adaptateur admet : à
    /// ajuster, ffprobe le décrit dans le délai et il a une durée ; à
    /// transcrire par whisper, c'est un WAV PCM 16 bits mono à 16 kHz.
    #[error("lire {} : {detail}", path.display())]
    AudioUnreadable {
        /// Fichier visé.
        path: PathBuf,
        /// Ce que la sonde, ou l'en-tête, en dit.
        detail: String,
    },
    /// Une transcription aboutit : whisper connaît la langue demandée, va
    /// au bout de l'audio et rend une langue qu'il connaît.
    #[error("transcrire {} : {detail}", path.display())]
    TranscriptionFailed {
        /// Fichier qu'on transcrivait.
        path: PathBuf,
        /// Ce que whisper en dit.
        detail: String,
    },
    /// Le rapport entre la durée mesurée et celle du segment se calcule à
    /// la milliseconde et tient dans un [`Ratio`] : un segment sous la
    /// demi-milliseconde, ou de plus de quarante-neuf jours, n'en donne pas.
    #[error("rapport des durées {measured} / {target} hors bornes")]
    RatioOutOfBounds {
        /// Durée mesurée sur le fichier.
        measured: Timecode,
        /// Durée du segment visé.
        target: Timecode,
    },
    /// L'ajustement aboutit : ffmpeg se lance, rend le fichier dans le
    /// délai et termine sans se plaindre.
    #[error("ajuster {} : {detail}", path.display())]
    FitFailed {
        /// Fichier qu'on ajustait.
        path: PathBuf,
        /// Ce que le lancement ou ffmpeg en dit.
        detail: String,
    },
    /// Un texte s'aligne sur une transcription qui a au moins un segment :
    /// sans elle, rien ne dit quand ses mots sont dits.
    #[error("transcription sans segment : aucun instant où placer le texte")]
    EmptyTranscript,
    /// Un mot que la transcription ne confirme pas se place entre ses
    /// voisins : l'intervalle qu'il reçoit se calcule dans l'étendue du
    /// temps rationnel.
    #[error("placer le mot « {text} » : {detail}")]
    WordUnplaced {
        /// Premier mot de la suite non placée, tel que le texte l'écrit.
        text: String,
        /// Ce que le calcul de l'intervalle en dit.
        detail: String,
    },
}
