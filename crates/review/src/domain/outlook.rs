//! La prévision du brouillon (SV-463) que le serveur rend avec le
//! contrôle pour un réseau visé (`timeline_inspect` avec `checks` et
//! `network`, sous `forecast`) : ce qu'un post comme ce montage va avec,
//! rapporté à l'ordinaire du compte, et les leviers du montage.
//!
//! **Des centièmes entiers** : le serveur arrondit au centième, et le
//! contrôle reste comparable à l'égal près.

use svarog_timeline::Timecode;

use super::ItemId;

/// Ce que la prévision dit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Forecast {
    /// Rien n'est prévu, et pourquoi : le code du serveur, et les posts
    /// terminés du réseau s'il les a comptés.
    Silent {
        /// `no_network`, `no_analysis`, `too_few_posts`, `no_model`,
        /// `empty_timeline`, ou un code plus récent.
        reason: String,
        /// Les posts terminés sur le réseau.
        posts: Option<usize>,
    },
    /// Une prévision.
    Told(Outlook),
}

/// Une prévision : la performance relative en centièmes (100 : l'ordinaire
/// du compte).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outlook {
    /// La médiane.
    pub median: u32,
    /// Ce qu'un post comme ça fait 8 fois sur 10 : de, à.
    pub interval: (u32, u32),
    /// Les posts terminés du réseau.
    pub posts: usize,
    /// La part des écarts que le modèle prédit, en centièmes, parfois
    /// négative.
    pub explained: i32,
    pub levers: Vec<Lever>,
}

/// Un levier : changer un facteur du montage va avec tant de plus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lever {
    /// `duration`, `cuts`, `subtitles`, `music`, `hook`, `opening_text`,
    /// `opening_voice`, `opening_cut`, `slot`, ou plus récent.
    pub factor: String,
    /// Le niveau du montage ; `None` s'il ne le dit pas (le créneau sans
    /// créneau prévu).
    pub from: Option<String>,
    pub to: String,
    /// L'effet et son intervalle à 80 %, en centièmes.
    pub effect: u32,
    pub interval: (u32, u32),
    /// `probable` ou `solide`.
    pub word: String,
    /// L'endroit du montage : l'instant, et les clips à choisir.
    pub at: Option<Timecode>,
    pub items: Vec<ItemId>,
    /// Le créneau vers lequel aller, pour un levier du créneau (SV-480).
    pub slot: Option<Slot>,
}

/// Un créneau de publication : le jour, et l'heure ronde à Paris.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    /// Depuis lundi (0).
    pub day: usize,
    /// De 0 à 23.
    pub hour: u8,
}
