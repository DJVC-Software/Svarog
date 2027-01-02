//! Ce que l'écran donne au moniteur à côté du bureau : la scène montrée,
//! la lecture et le choix.

use svarog_timeline::Timecode;

use crate::album::Album;
use crate::domain::{ItemId, Reading, Scene, Shot, Shuttle, Subtitles};

/// Ce que l'écran donne au moniteur, à côté du bureau.
pub(in crate::window) struct Feed<'a> {
    /// La scène que la timeline montre : celle du bloc ouvert, ou celle
    /// du projet (SV-551).
    pub(in crate::window) scene: &'a Scene,
    /// Les sous-titres lus, que le moniteur dessine ; `None` dans un bloc
    /// ouvert, où ils ne sont pas au temps de la scène (SV-551).
    pub(in crate::window) subtitles: Option<&'a Subtitles>,
    pub(in crate::window) tape: &'a Tape<'a>,
    /// Le clip ou le calque choisi.
    pub(in crate::window) chosen: Option<&'a ItemId>,
    pub(in crate::window) playhead: Timecode,
    /// Vrai si une écriture peut partir : aucun appel en vol, aucun geste
    /// tenu sur la timeline.
    pub(in crate::window) free: bool,
    /// Les pics que le vumètre général lit (SV-413), et la tête de lecture
    /// pendant une lecture, `None` à l'arrêt.
    pub(in crate::window) album: &'a Album,
    pub(in crate::window) listening: Option<Timecode>,
    /// Le texte du calque que l'on tape, que les titres montrent (SV-470).
    pub(in crate::window) draft: Option<(&'a ItemId, &'a str)>,
}

/// Ce que la lecture donne au moniteur.
pub(in crate::window) struct Tape<'a> {
    /// L'image que le lecteur montre, et son rang.
    pub(in crate::window) still: Option<(&'a Shot, u64)>,
    /// Où en est la lecture du modèle.
    pub(in crate::window) reading: &'a Reading,
    /// Ce que le dernier lancement du lecteur laisse à dire.
    pub(in crate::window) trouble: Option<&'static str>,
    /// Le sens et la vitesse de la lecture qui défile (SV-481).
    pub(in crate::window) shuttle: Option<Shuttle>,
    /// La boucle entre l'entrée et la sortie est mise.
    pub(in crate::window) looping: bool,
    /// L'instant du morceau en rendu que la lecture attend.
    pub(in crate::window) waiting: Option<Timecode>,
}
