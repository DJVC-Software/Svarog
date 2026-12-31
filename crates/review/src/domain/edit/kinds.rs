//! Les petites énumérations des opérations (`op.rs`), hors de leur
//! fichier, que l'énumération des opérations remplit déjà.

/// Ce qu'un glissement déplace (SV-468).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glide {
    /// `slip` : la part jouée dans le média ; le clip reste en place.
    Slip,
    /// `slide` : le clip, ses voisins rognés ou allongés d'autant.
    Slide,
}

/// Ce que devient la place d'un clip retiré.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    /// Le trou se referme : ce qui suivait sur sa piste avance (Suppr).
    Close,
    /// Le trou reste : rien d'autre ne bouge (Maj+Suppr).
    Leave,
}

/// Le réglage d'une piste que la fenêtre change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackSetting {
    /// Muette, le rendu la tait ; ou non.
    Muted(bool),
    /// Verrouillée, le serveur y refuse toute écriture ; ou non.
    Locked(bool),
    /// Son volume, en pour cent, de 0 à 400 (SV-378).
    Volume(u16),
    /// En solo, seules les pistes en solo s'entendent ; ou non (SV-413).
    Solo(bool),
    /// Son panoramique, de −100 à 100 (SV-413).
    Pan(i32),
    /// Guide, entendue en lecture et jamais rendue ; ou non (SV-485).
    Guide(bool),
}
