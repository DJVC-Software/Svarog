//! Le réglage des onglets (SV-369) : leur ordre dans la barre, et ceux
//! qu'on a cachés. Ce qui se relit du disque est jugé ici : un onglet
//! inconnu s'oublie, un doublon aussi, un onglet absent reprend sa place à
//! la fin, et Montage comme Réglages ne restent jamais cachés.
//!
//! **Comptes et Analytique sont devenus Diffusion** (SV-409) : un fichier
//! d'avant les nomme encore. Chacun se relit Diffusion, au rang du premier
//! des deux ; elle n'est cachée que si les deux l'étaient, puisqu'on
//! voyait encore l'un d'eux.
//!
//! **L'aimant de la musique y est gardé aussi** (SV-452) : le seul réglage
//! du montage que Réglages porte. Une valeur inconnue se relit par défaut,
//! chaque temps.
//!
//! **Et la disposition des fenêtres détachées** (SV-456, `split/`) : ce
//! qui a sa fenêtre, sa place et sa taille. Un fichier d'avant n'en dit
//! rien, et tout s'ouvre rattaché.

use serde::{Deserialize, Serialize};

use crate::domain::MusicSnap;
use crate::split::Layout;

/// Un onglet du poste.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tab {
    /// L'écran de montage, et l'accueil avant lui.
    Editing,
    /// Les comptes Buffer : leurs chiffres, la publication, les posts et
    /// les clés (SV-409).
    #[serde(alias = "accounts", alias = "analytics")]
    Broadcast,
    /// Les liens téléchargés en médias (SV-371).
    Converter,
    /// Les réglages du poste.
    Settings,
}

/// Les onglets, dans leur ordre par défaut. Un onglet né après un fichier
/// écrit y manque : sa lecture l'ajoute à la fin.
const ALL: [Tab; 4] = [Tab::Editing, Tab::Broadcast, Tab::Converter, Tab::Settings];

/// Les noms d'avant Diffusion (SV-409), que ses alias relisent.
const MERGED: [&str; 2] = ["accounts", "analytics"];

impl Tab {
    /// Le nom que la barre et les réglages montrent.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Editing => "Montage",
            Self::Broadcast => "Diffusion",
            Self::Converter => "Convertisseur",
            Self::Settings => "Réglages",
        }
    }

    /// Vrai si l'onglet peut se cacher.
    #[must_use]
    pub const fn hideable(self) -> bool {
        matches!(self, Self::Broadcast | Self::Converter)
    }
}

/// L'ordre des onglets dans la barre, et ceux qu'on a cachés.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TabsConfig {
    order: Vec<Tab>,
    #[serde(default)]
    hidden: Vec<Tab>,
    /// Ce que l'aimant de la timeline prend de la musique (SV-452).
    #[serde(default)]
    snap: MusicSnap,
    /// Les fenêtres détachées (SV-456), et les panneaux masqués (SV-467),
    /// sous `windows` et `masked`.
    #[serde(flatten)]
    windows: Layout,
}

impl Default for TabsConfig {
    fn default() -> Self {
        Self {
            order: ALL.to_vec(),
            hidden: Vec::new(),
            snap: MusicSnap::default(),
            windows: Layout::default(),
        }
    }
}

/// Ce que le fichier porte, avant jugement : un onglet d'une version
/// future, ou mal écrit, ne fait pas refuser les autres.
#[derive(Deserialize)]
struct Written {
    #[serde(default)]
    order: Vec<String>,
    #[serde(default)]
    hidden: Vec<String>,
    #[serde(default)]
    snap: serde_json::Value,
    #[serde(default)]
    windows: serde_json::Value,
    #[serde(default)]
    masked: serde_json::Value,
}

fn parse(names: &[String]) -> impl Iterator<Item = Tab> + '_ {
    names
        .iter()
        .filter_map(|name| serde_json::from_value(serde_json::Value::String(name.clone())).ok())
}

/// Les noms cachés de `names`, sans ceux d'avant Diffusion si l'un des
/// deux restait montré.
fn still_hidden(names: Vec<String>) -> Vec<String> {
    let both = MERGED
        .iter()
        .all(|merged| names.iter().any(|name| name == merged));
    names
        .into_iter()
        .filter(|name| both || !MERGED.contains(&name.as_str()))
        .collect()
}

impl TabsConfig {
    /// Le réglage que `bytes` portent, jugé ; l'ordre par défaut s'ils ne
    /// se lisent pas.
    #[must_use]
    pub fn read(bytes: &[u8]) -> Self {
        let Ok(written) = serde_json::from_slice::<Written>(bytes) else {
            return Self::default();
        };
        let mut order: Vec<Tab> = Vec::new();
        for tab in parse(&written.order).chain(ALL) {
            if !order.contains(&tab) {
                order.push(tab);
            }
        }
        let mut hidden: Vec<Tab> = Vec::new();
        for tab in parse(&still_hidden(written.hidden)) {
            if tab.hideable() && !hidden.contains(&tab) {
                hidden.push(tab);
            }
        }
        let snap = serde_json::from_value(written.snap).unwrap_or_default();
        let mut windows = Layout::read(written.windows);
        windows.read_masked(written.masked);
        Self {
            order,
            hidden,
            snap,
            windows,
        }
    }

    /// Ce que l'aimant de la timeline prend de la musique.
    #[must_use]
    pub const fn snap(&self) -> MusicSnap {
        self.snap
    }

    /// Change ce que l'aimant prend de la musique.
    pub(super) const fn set_snap(&mut self, snap: MusicSnap) {
        self.snap = snap;
    }

    /// Les fenêtres détachées.
    #[must_use]
    pub(crate) const fn layout(&self) -> &Layout {
        &self.windows
    }

    /// Les fenêtres détachées, à changer.
    pub(crate) const fn layout_mut(&mut self) -> &mut Layout {
        &mut self.windows
    }

    /// Le réglage tel que le fichier le garde.
    ///
    /// # Errors
    ///
    /// Celle de `serde_json`, qui n'arrive pas sur ces types.
    pub fn write(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec_pretty(self)
    }

    /// Les onglets que la barre montre, dans son ordre.
    #[must_use]
    pub fn shown(&self) -> Vec<Tab> {
        self.order
            .iter()
            .copied()
            .filter(|tab| !self.hidden.contains(tab))
            .collect()
    }

    /// Tous les onglets, dans l'ordre de la barre, et si chacun est caché.
    pub(super) fn rows(&self) -> impl Iterator<Item = (Tab, bool)> + '_ {
        self.order
            .iter()
            .map(|tab| (*tab, self.hidden.contains(tab)))
    }

    /// Montre ou cache `tab` ; sans effet sur un onglet qui ne se cache pas.
    pub(super) fn set_hidden(&mut self, tab: Tab, hidden: bool) {
        self.hidden.retain(|other| *other != tab);
        if hidden && tab.hideable() {
            self.hidden.push(tab);
        }
    }

    /// Échange l'onglet au rang `index` avec celui qui le suit.
    pub(super) fn swap_down(&mut self, index: usize) {
        if index + 1 < self.order.len() {
            self.order.swap(index, index + 1);
        }
    }
}
