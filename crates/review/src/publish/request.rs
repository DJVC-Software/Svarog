//! Une publication telle que Diffusion la saisit (SV-372), et ce
//! qui la refuse avant tout envoi, repris de `Demande::valider` du site :
//! chaque post créé compte dans les limites de Buffer, et un fichier
//! déposé pour rien encombre le site.

use std::path::{Path, PathBuf};

use crate::buffer::Account;

/// La légende la plus longue qu'Instagram accepte.
pub(crate) const CAPTION_MAX: usize = 2_200;
/// Les fichiers d'un carrousel, au plus.
const FILES_MAX: usize = 20;
/// X ne prend pas un cinquième média dans un post.
const X_FILES_MAX: usize = 4;

/// Le genre d'un post. Reel, story et carrousel sont ceux d'Instagram ; un
/// texte part sans fichier, là où le réseau le publie (X).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    #[default]
    Reel,
    Story,
    Post,
    Carousel,
    Text,
}

impl Kind {
    /// Tous les genres, dans l'ordre du site.
    pub(crate) const ALL: [Self; 5] = [
        Self::Reel,
        Self::Story,
        Self::Post,
        Self::Carousel,
        Self::Text,
    ];

    /// Le nom que l'onglet montre.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Reel => "Reel",
            Self::Story => "Story",
            Self::Post => "Post",
            Self::Carousel => "Carrousel",
            Self::Text => "Texte",
        }
    }

    /// Le nom qu'Instagram lui donne dans la requête de Buffer.
    pub(crate) const fn wire(self) -> &'static str {
        match self {
            Self::Reel => "reel",
            Self::Story => "story",
            Self::Post => "post",
            Self::Carousel => "carousel",
            Self::Text => "text",
        }
    }
}

/// Une publication saisie : `when` absent, elle part tout de suite.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Request {
    /// Les identifiants Buffer des comptes choisis.
    pub channels: Vec<String>,
    /// Les fichiers, dans l'ordre du carrousel.
    pub files: Vec<PathBuf>,
    pub kind: Kind,
    pub caption: String,
    /// L'instant de publication, en secondes depuis l'époque Unix.
    pub when: Option<i64>,
    /// Déclaré généré par IA, là où le réseau le demande.
    pub ai: bool,
}

/// Ce qui refuse une publication avant tout envoi.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Refusal {
    #[error("aucun compte choisi")]
    NoChannel,
    #[error("aucun fichier choisi")]
    NoFile,
    #[error("légende : 2200 caractères au plus")]
    Caption,
    #[error("heure déjà passée")]
    Past,
    #[error("une story ou un reel : un seul fichier")]
    OnlyOne,
    #[error("un carrousel : de 2 à 20 fichiers")]
    Carousel,
    #[error("un post : un seul fichier")]
    OnePost,
    #[error("un texte : aucun fichier")]
    TextOnly,
    #[error("texte vide")]
    EmptyText,
    #[error("{0} : ni image ni vidéo")]
    NotMedia(String),
    #[error("compte inconnu de Buffer : {0}")]
    UnknownChannel(String),
    #[error("{0} : déconnecté de Buffer")]
    Disconnected(String),
    #[error("{0} : un fichier attendu")]
    MediaRequired(String),
    #[error("{0} : 4 fichiers au plus sur X")]
    TooManyForX(String),
}

/// Ce qu'un fichier est, d'après son extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Media {
    Video,
    Image,
}

/// Ce qu'est `path`, s'il est une image ou une vidéo.
pub(crate) fn media_of(path: &Path) -> Option<Media> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "mp4" | "mov" | "m4v" | "webm" | "mkv" => Some(Media::Video),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "heic" => Some(Media::Image),
        _ => None,
    }
}

impl Request {
    /// La saisie seule, à l'instant `now`.
    pub(crate) fn validate(&self, now: i64) -> Result<(), Refusal> {
        let count = self.files.len();
        if self.channels.is_empty() {
            return Err(Refusal::NoChannel);
        }
        if count == 0 && self.kind != Kind::Text {
            return Err(Refusal::NoFile);
        }
        if self.caption.chars().count() > CAPTION_MAX {
            return Err(Refusal::Caption);
        }
        if self.when.is_some_and(|when| when <= now) {
            return Err(Refusal::Past);
        }
        if let Some(file) = self.files.iter().find(|file| media_of(file).is_none()) {
            return Err(Refusal::NotMedia(file.display().to_string()));
        }
        match self.kind {
            Kind::Text if count != 0 => Err(Refusal::TextOnly),
            Kind::Text if self.caption.trim().is_empty() => Err(Refusal::EmptyText),
            Kind::Post if count != 1 => Err(Refusal::OnePost),
            Kind::Reel | Kind::Story if count != 1 => Err(Refusal::OnlyOne),
            Kind::Carousel if !(2..=FILES_MAX).contains(&count) => Err(Refusal::Carousel),
            _ => Ok(()),
        }
    }

    /// Les comptes choisis parmi `known`, refusés d'avance si leur réseau
    /// ne publierait pas la saisie.
    pub(crate) fn chosen<'a>(&self, known: &'a [Account]) -> Result<Vec<&'a Account>, Refusal> {
        let mut chosen = Vec::new();
        for id in &self.channels {
            let account = known
                .iter()
                .find(|account| &account.id == id)
                .ok_or_else(|| Refusal::UnknownChannel(id.clone()))?;
            let name = || account.name.clone();
            if account.disconnected {
                return Err(Refusal::Disconnected(name()));
            }
            let picky = matches!(account.network.as_str(), "instagram" | "tiktok");
            if self.kind == Kind::Text && picky {
                return Err(Refusal::MediaRequired(name()));
            }
            if account.network == "twitter" && self.files.len() > X_FILES_MAX {
                return Err(Refusal::TooManyForX(name()));
            }
            chosen.push(account);
        }
        Ok(chosen)
    }
}
