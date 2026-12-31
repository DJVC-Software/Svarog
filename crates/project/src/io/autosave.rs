//! La sauvegarde automatique : ce qu'un agent a fait depuis la dernière
//! sauvegarde explicite, posé à côté du projet pour qu'un plantage ne
//! l'emporte pas.
//!
//! [`Autosave`] écrit le projet dans `<nom>.autosave.svarog`, frère du
//! fichier et nommé par lui comme l'ADR 0005 le prévoit, jamais dans
//! `<nom>.svarog.d/` — ce répertoire ne porte que ce que le projet
//! référence. L'appelant l'appelle après chaque commande ; elle n'écrit
//! que si son intervalle est écoulé depuis sa dernière écriture. Deux
//! cents commandes en une minute ne coûtent alors qu'une écriture par
//! intervalle, là où écrire à chaque commande réécrirait le texte
//! canonique entier à chaque fois — des dizaines de millisecondes sur un
//! projet de 10 000 clips (ADR 0005, « Coût mesuré »).
//!
//! L'instant lui est donné, jamais lu : l'horloge est à l'appelant (ADR
//! 0005), un test la fixe et rien n'attend. C'est un [`Instant`] et non
//! une date en secondes Unix comme celles du fichier : un intervalle se
//! mesure sur une horloge qui ne recule pas, là où un ajustement de
//! l'horloge du système figerait les écritures pendant sa correction ou
//! les ferait toutes partir d'un coup.
//!
//! **Ce qu'une reprise par ce fichier ne retrouve pas : le répertoire
//! frère.** `<nom>.autosave.svarog` est un fichier de projet — c'est le
//! sens de l'extension gardée en dernier —, et l'ouvrir en place est la
//! reprise prévue ; mais le répertoire frère est dérivé du chemin **ouvert**
//! (`io/sibling.rs`), donc `<nom>.autosave.svarog.d/`, que rien n'a jamais
//! écrit. L'index des pistes de sous-titres, lui, est dans le fichier repris
//! ([`ProjectParts::subtitles`](crate::ProjectParts)) : un projet repris
//! ainsi porte ses pistes et ne trouve plus leurs textes, qui sont restés
//! sous `<nom>.svarog.d/`. Retrancher l'infixe ferait partager un même
//! répertoire frère à deux projets distincts et perdrait une attache en
//! silence ; le piège est donc nommé, mesuré
//! (`tests/service/subtitles.rs`) et ticketé (SV-278), non contourné.
//!
//! Une sauvegarde explicite rend la sienne caduque : [`Autosave::clear`]
//! l'efface, et la commande suivante en réécrit une sans attendre
//! l'intervalle — c'est elle qui rend le fichier de projet incomplet.
//! Au chargement, [`is_newer_than`] dit à `load.rs` si le fichier laissé
//! par un plantage a survécu, et [`LoadReport::autosave_available`] le
//! rapporte.
//!
//! [`LoadReport::autosave_available`]: crate::LoadReport::autosave_available

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::domain::ProjectParts;
use crate::error::Error;
use crate::io::save;

/// Ce qui s'insère avant l'extension du fichier pour nommer la sauvegarde
/// automatique : `projet.svarog` donne `projet.autosave.svarog` (ADR 0005).
const AUTOSAVE_INFIX: &str = "autosave";

/// La sauvegarde automatique d'un projet : le fichier qu'elle écrit, ce
/// qui doit s'écouler entre deux écritures, et quand elle a écrit pour la
/// dernière fois.
///
/// Se construit par [`Autosave::new`] sur le chemin du fichier de projet,
/// s'appelle par [`Autosave::record`] après chaque commande et s'efface
/// par [`Autosave::clear`] après une sauvegarde explicite.
#[derive(Debug)]
pub struct Autosave {
    /// Le fichier écrit : `<nom>.autosave.svarog`, frère du projet.
    path: PathBuf,
    /// Ce qui doit s'écouler entre deux écritures.
    interval: Duration,
    /// L'instant de la dernière écriture ; `None` tant qu'il n'y en a pas
    /// eu, et de nouveau après un effacement.
    written_at: Option<Instant>,
}

impl Autosave {
    /// La sauvegarde automatique du projet écrit en `path`, qui n'écrit
    /// pas deux fois en moins de `interval`. Elle n'écrit rien ici : la
    /// première commande le fait.
    #[must_use]
    pub fn new(interval: Duration, path: &Path) -> Self {
        Self {
            path: autosave_path(path),
            interval,
            written_at: None,
        }
    }

    /// Le fichier qu'elle écrit, `<nom>.autosave.svarog` : c'est lui que
    /// [`LoadReport::autosave_available`] signale, et c'est par lui que
    /// l'appelant reprend ce qu'un plantage a laissé.
    ///
    /// [`LoadReport::autosave_available`]: crate::LoadReport::autosave_available
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// À appeler après chaque commande, `now` étant l'instant de cette
    /// commande : écrit `project` dans son fichier si l'intervalle est
    /// écoulé depuis la dernière écriture, ne touche rien sinon.
    ///
    /// Un [`Project`](crate::Project) se passe tel quel ; un projet
    /// ouvert, dont la timeline vit dans un `Editor` et l'index dans le
    /// service des médias, passe ses pièces ([`ProjectParts`]).
    ///
    /// # Errors
    ///
    /// [`Error::Json`] si le projet ne s'écrit pas en JSON ; aucune valeur
    /// du domaine n'est dans ce cas. [`Error::Unwritable`] si le
    /// provisoire à côté du fichier ne se crée pas, ne se remplit pas, ne
    /// se synchronise pas ou ne se renomme pas ; la sauvegarde automatique
    /// précédente garde alors son contenu, et l'instant de la dernière
    /// écriture ne bouge pas — la commande suivante réessaie.
    pub fn record<'a>(
        &mut self,
        project: impl Into<ProjectParts<'a>>,
        now: Instant,
    ) -> Result<(), Error> {
        if !self.is_due(now) {
            return Ok(());
        }
        self.write(project)?;
        self.written_at = Some(now);
        Ok(())
    }

    /// Efface la sauvegarde automatique : à appeler après une sauvegarde
    /// explicite, qui la rend caduque. La commande suivante en réécrit une
    /// sans attendre l'intervalle. Un fichier absent n'est pas une erreur :
    /// aucune commande n'avait encore écrit.
    ///
    /// # Errors
    ///
    /// [`Error::Unremovable`] si le fichier existe et résiste à
    /// l'effacement.
    pub fn clear(&mut self) -> Result<(), Error> {
        // Remis à zéro même si l'effacement échoue : le projet vient
        // d'être sauvegardé, ce qui suit est du travail non sauvegardé.
        self.written_at = None;
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(Error::Unremovable {
                path: self.path.clone(),
                source,
            }),
        }
    }

    /// L'intervalle est-il écoulé depuis la dernière écriture ? Sans
    /// écriture précédente, il l'est : la première commande après une
    /// ouverture ou une sauvegarde explicite est celle qui rend le fichier
    /// de projet incomplet, et c'est de là qu'il y a quelque chose à
    /// garder.
    fn is_due(&self, now: Instant) -> bool {
        self.written_at
            .is_none_or(|written| now.saturating_duration_since(written) >= self.interval)
    }

    /// Le projet dans son fichier, par le provisoire synchronisé de
    /// [`save`](crate::save) puis un renommage : une coupure pendant
    /// l'écriture perdrait justement ce que cette sauvegarde garde. Sans
    /// `.bak` en revanche — la version précédente d'une sauvegarde
    /// automatique est le fichier de projet lui-même, et l'ADR 0005 ne
    /// donne au projet que trois fichiers de travail.
    fn write<'a>(&self, project: impl Into<ProjectParts<'a>>) -> Result<(), Error> {
        let temp = save::write_temp(project, &self.path)?;
        if let Err(source) = fs::rename(&temp, &self.path) {
            save::discard(&temp);
            return Err(Error::Unwritable {
                path: self.path.clone(),
                source,
            });
        }
        Ok(())
    }
}

/// Le fichier de la sauvegarde automatique du projet écrit en `path` : son
/// extension précédée de `autosave`, `projet.svarog` donnant
/// `projet.autosave.svarog` (ADR 0005). L'extension reste la dernière : ce
/// qui ouvre un projet ouvre aussi ce fichier, qui en est un. Un chemin
/// sans extension reçoit `.autosave` — il reste un frère, nommé par lui,
/// et ne peut pas être le fichier de projet.
fn autosave_path(path: &Path) -> PathBuf {
    match path.extension() {
        Some(extension) => path
            .with_extension(AUTOSAVE_INFIX)
            .with_added_extension(extension),
        None => path.with_added_extension(AUTOSAVE_INFIX),
    }
}

/// La sauvegarde automatique du projet écrit en `path` a-t-elle été écrite
/// après lui ? C'est ce que le chargement rapporte : un fichier plus
/// récent que le projet est ce qu'une sauvegarde explicite aurait effacé,
/// donc ce qu'un plantage a laissé.
pub(crate) fn is_newer_than(path: &Path) -> bool {
    let modified = |path: &Path| fs::metadata(path).and_then(|entry| entry.modified()).ok();
    match (modified(&autosave_path(path)), modified(path)) {
        (Some(autosave), Some(project)) => autosave > project,
        // Absente, ou que le système ne sait pas dater : rien à offrir, et
        // le projet s'ouvre quand même — un frère ne bloque jamais
        // l'ouverture (ADR 0005).
        _ => false,
    }
}
