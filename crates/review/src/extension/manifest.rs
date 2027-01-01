//! Le manifeste `extension.toml` d'une extension (ADR 0019), jugé à la
//! frontière : ce qu'il porte n'est lancé qu'une fois tout validé ici.
//!
//! **Le nom est celui du dossier.** Une extension se reconnaît par son
//! dossier ; un manifeste copié d'une autre sans changer son nom ferait
//! deux extensions du même nom, et l'activation de l'une vaudrait pour
//! l'autre.
//!
//! **La commande est un tableau d'arguments**, jamais une ligne qu'un shell
//! découperait (docs/INGENIERIE.md § 7). Un caractère nul n'y entre pas :
//! l'OS couperait l'argument là, et ce que Réglages montre ne serait plus
//! ce qui est lancé.

use serde::Deserialize;
use std::path::Path;

use svarog_render::{EffectDef, FileError};

use svarog_media::generated::{GeneratorSpec, WrittenGenerator};

use super::generator;
use super::pane::{self, Pane};
use super::socket::{self, Socket};

/// Le plus long nom admis.
const NAME_MAX: usize = 40;
/// Le plus long titre, version ou argument admis : assez pour tout ce
/// qu'on écrit à la main, assez peu pour tenir dans Réglages.
const FIELD_MAX: usize = 200;
/// La plus longue description admise.
const DESCRIPTION_MAX: usize = 1_000;
/// Le plus d'arguments admis, programme compris.
const ARGS_MAX: usize = 32;

/// Une extension telle que son manifeste la décrit, validée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// `[a-z0-9-]`, de 1 à 40 caractères, le nom de son dossier.
    pub name: String,
    /// Le nom montré.
    pub title: String,
    /// La version, telle que l'auteur l'écrit.
    pub version: String,
    /// Ce qu'elle fait, en une phrase ou deux ; vide si l'auteur n'a rien
    /// écrit.
    pub description: String,
    /// Le programme, puis ses arguments, lancés depuis le dossier ; vide
    /// pour une extension qui n'apporte que des effets.
    pub command: Vec<String>,
    /// Vrai si elle fournit des outils au montage : le défaut, quand
    /// `provides` manque.
    pub tools: bool,
    /// La fiche du connecteur de publication qu'elle fournit (SV-498),
    /// si `provides` le dit.
    pub connector: Option<Socket>,
    /// L'onglet ou la carte qu'elle remplit de blocs (SV-498), si
    /// `provides` le dit.
    pub pane: Option<Pane>,
    /// Les générateurs de médias qu'elle fournit (SV-512), si `provides`
    /// le dit ; aucun sinon.
    pub generators: Vec<GeneratorSpec>,
    /// Les effets qu'elle apporte aux clips (SV-510), si `provides` le
    /// dit ; aucun sinon.
    pub effects: Vec<EffectDef>,
}

/// Ce que le fichier porte, avant jugement.
#[derive(Deserialize)]
struct Written {
    name: String,
    title: String,
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    command: Vec<String>,
    #[serde(default)]
    provides: Option<Vec<String>>,
    #[serde(default)]
    connector: Option<socket::Written>,
    #[serde(default)]
    panel: Option<pane::Written>,
    #[serde(default)]
    generator: Vec<WrittenGenerator>,
    effects: Option<Vec<EffectDef>>,
}

/// Ce qu'une extension peut fournir, par son nom au manifeste.
const PROVIDES: [&str; 5] = ["tools", "connector", "panel", "generator", "effect"];
/// Le plus d'effets qu'une extension apporte.
const EFFECTS_MAX: usize = 32;

/// Pourquoi un manifeste est refusé : ce que Réglages montre.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ManifestError {
    /// Le fichier n'est pas du TOML, ou il y manque un champ.
    #[error("manifeste illisible : {0}")]
    Syntax(String),
    /// Le nom n'est pas fait de `[a-z0-9-]`, ou sa longueur dépasse.
    #[error("nom « {0} » : seulement a-z, 0-9 et -, de 1 à 40 caractères")]
    Name(String),
    /// Le nom n'est pas celui du dossier.
    #[error("nom « {name} » : le dossier s'appelle « {folder} »")]
    Folder {
        /// Le nom que le manifeste porte.
        name: String,
        /// Le nom du dossier.
        folder: String,
    },
    /// Un champ est vide ou trop long.
    #[error("champ « {0} » vide ou trop long")]
    Field(&'static str),
    /// La commande est vide, trop longue, ou porte un argument vide ou
    /// un caractère nul.
    #[error("commande : de 1 à 32 arguments, chacun non vide et sans caractère nul")]
    Command,
    /// `provides` nomme autre chose que `tools`, `connector` et `panel`,
    /// ou rien ; ou la section `[connector]` ou `[panel]` manque à qui le
    /// fournit, ou est là sans lui.
    #[error(
        "provides : « tools », « connector », « panel », « generator », « effect », chacun des quatre derniers avec sa section"
    )]
    Provides,
    /// `[[effects]]` vide, trop long, ou deux effets du même identifiant.
    #[error("effets : de 1 à 32, aux identifiants distincts")]
    Effects,
    /// Un fichier du paquet qu'un effet nomme, absent ou hors du dossier
    /// de l'extension (SV-541).
    #[error("effet « {effect} » : {source}")]
    File {
        /// L'effet.
        effect: String,
        /// Le refus du fichier.
        source: FileError,
    },
    /// Un générateur de médias mal décrit, ou `generator` mêlé à ce
    /// qu'une extension ne fournit qu'en restant lancée (SV-512).
    #[error("{0}")]
    Generator(String),
}

impl Manifest {
    /// Le manifeste que `text` porte, pour l'extension du dossier
    /// `folder`.
    ///
    /// # Errors
    ///
    /// [`ManifestError`] dit la première règle que le manifeste enfreint.
    pub fn parse(text: &str, folder: &str) -> Result<Self, ManifestError> {
        let written: Written =
            toml::from_str(text).map_err(|error| ManifestError::Syntax(error.message().into()))?;
        judge_name(&written.name, folder)?;
        field("title", &written.title, FIELD_MAX)?;
        field("version", &written.version, FIELD_MAX)?;
        if written.description.chars().count() > DESCRIPTION_MAX {
            return Err(ManifestError::Field("description"));
        }
        let provides = provided(written.provides)?;
        let wants = |name: &str| provides.iter().any(|given| given == name);
        // Des effets seuls ne lancent aucun processus : leur extension
        // peut n'avoir aucune commande (SV-510).
        let runs = ["tools", "connector", "panel", "generator"]
            .into_iter()
            .any(wants);
        if runs || !written.command.is_empty() {
            judge_command(&written.command)?;
        }
        let connector = section(
            wants("connector"),
            written.connector,
            socket::Written::judge,
        )?;
        let pane = section(wants("panel"), written.panel, pane::Written::judge)?;
        let generators = generator::judged(&provides, written.generator)?;
        let effects = section(wants("effect"), written.effects, judge_effects)?.unwrap_or_default();
        Ok(Self {
            name: written.name,
            title: written.title,
            version: written.version,
            description: written.description,
            command: written.command,
            tools: wants("tools"),
            connector,
            pane,
            generators,
            effects,
        })
    }
}

impl Manifest {
    /// Le manifeste dont les fichiers du paquet que nomment ses effets
    /// sont résolus sous `dir`, le dossier de l'extension.
    ///
    /// # Errors
    ///
    /// [`ManifestError::File`] pour le premier fichier refusé.
    pub(crate) fn rooted(mut self, dir: &Path) -> Result<Self, ManifestError> {
        self.effects = self
            .effects
            .into_iter()
            .map(|effect| {
                let id = effect.id.to_string();
                effect
                    .rooted(dir)
                    .map_err(|source| ManifestError::File { effect: id, source })
            })
            .collect::<Result<_, _>>()?;
        Ok(self)
    }
}

/// Ce que `provides` nomme, `["tools"]` s'il manque ; refusé vide ou
/// nommant autre chose que [`PROVIDES`].
fn provided(provides: Option<Vec<String>>) -> Result<Vec<String>, ManifestError> {
    let provides = provides.unwrap_or_else(|| vec!["tools".to_owned()]);
    let known = provides
        .iter()
        .all(|name| PROVIDES.contains(&name.as_str()));
    if provides.is_empty() || !known {
        return Err(ManifestError::Provides);
    }
    Ok(provides)
}

/// Le nom, s'il est fait de `[a-z0-9-]`, borné, et celui du dossier.
fn judge_name(name: &str, folder: &str) -> Result<(), ManifestError> {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if name.is_empty() || name.len() > NAME_MAX || !name.chars().all(allowed) {
        return Err(ManifestError::Name(name.into()));
    }
    if name != folder {
        return Err(ManifestError::Folder {
            name: name.into(),
            folder: folder.into(),
        });
    }
    Ok(())
}

/// `value`, s'il n'est ni vide, ni fait de blancs, ni plus long que `max`.
fn field(name: &'static str, value: &str, max: usize) -> Result<(), ManifestError> {
    let empty = value.trim().is_empty();
    if empty || value.chars().count() > max {
        return Err(ManifestError::Field(name));
    }
    Ok(())
}

/// La commande, si elle a de 1 à 32 arguments non vides, sans nul.
fn judge_command(command: &[String]) -> Result<(), ManifestError> {
    let fine =
        |arg: &String| !arg.is_empty() && !arg.contains('\0') && arg.chars().count() <= FIELD_MAX;
    if command.is_empty() || command.len() > ARGS_MAX || !command.iter().all(fine) {
        return Err(ManifestError::Command);
    }
    Ok(())
}

/// Les effets, s'ils sont de 1 à 32 aux identifiants distincts ; chacun
/// est déjà jugé à la lecture (`svarog_render::EffectDef`).
fn judge_effects(effects: Vec<EffectDef>) -> Result<Vec<EffectDef>, ManifestError> {
    let mut ids: Vec<&str> = effects.iter().map(|effect| effect.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    if effects.is_empty() || effects.len() > EFFECTS_MAX || ids.len() != effects.len() {
        return Err(ManifestError::Effects);
    }
    Ok(effects)
}

/// La section d'un `provides` : jugée si `provides` la promet, refusée
/// si elle manque alors, ou si elle est là sans lui.
fn section<W, T>(
    wanted: bool,
    written: Option<W>,
    judge: fn(W) -> Result<T, ManifestError>,
) -> Result<Option<T>, ManifestError> {
    match (wanted, written) {
        (true, Some(written)) => judge(written).map(Some),
        (false, None) => Ok(None),
        (true, None) | (false, Some(_)) => Err(ManifestError::Provides),
    }
}
