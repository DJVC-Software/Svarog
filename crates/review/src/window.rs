//! La fenêtre de revue, dessinée par egui : elle relit ce que son serveur a
//! répondu, lui adresse l'appel suivant, et montre où elle en est (SV-240).
//!
//! Elle ne sait pas quelle fenêtre native l'accueille : le binaire la loge
//! dans eframe, les épreuves dans un harnais `egui_kittest`. Elle ne tient
//! aucun projet : ce qu'elle montre des pistes est la scène que
//! `timeline_inspect` a rendue, et le seul verrou posé sur le `.svarog` est
//! celui d'un serveur — en attache enfant, le sien, rendu par
//! `project_close` avant que la scène ne se montre ; sur le serveur partagé,
//! celui du processus, que la fenêtre ne ferme jamais (`client/shared.rs`).
//!
//! **Le fil de la fenêtre n'attend jamais le serveur.** À chaque image, il
//! vide la file des réponses sans bloquer et dépose l'appel suivant sans
//! bloquer ; l'appel voyage sur le runtime de l'adaptateur. Une réponse
//! arrivée entre deux images réveille la fenêtre par [`Wake`], et c'est
//! l'image suivante qui la lit.
//!
//! **L'écran d'un logiciel de montage** (SV-349, SV-357) : la barre du
//! projet en haut (`bar.rs`), les médias à gauche (`library.rs`),
//! l'inspecteur de ce qu'un clic a choisi, clip ou calque, à droite
//! (`inspector.rs`), le moniteur au centre (`monitor.rs`), la timeline en
//! bas. Une fenêtre étroite ne garde
//! que la barre et la timeline (`screen.rs`) : la timeline y garderait
//! sinon moins de place que les panneaux.
//!
//! **Un geste devient une écriture une fois l'image dessinée** (SV-242) :
//! l'opération que la vue rend est proposée au modèle, qui la rend en
//! appel s'il n'en attend aucune autre, et l'appel part sans attendre. Ce
//! que l'écriture laisse à dire s'affiche dans la barre : un refus tel que
//! le serveur l'écrit, son code puis son message, ou le constat d'un état
//! qui ne vient pas de lui ; puis, si la relecture qui suit n'a rendu
//! aucune scène, « non relu » et ce qui l'a empêchée. `Annuler` et
//! `Rétablir` sont des écritures comme un geste ; `Titre`, un champ de
//! l'inspecteur validé et `Retirer` aussi (SV-351), `Titre` dans la police
//! que le contexte dessine (`look.rs`), et rien sans elle. Un média porté
//! de la liste sur une piste aussi, et des fichiers déposés sur la fenêtre
//! s'importent de même (SV-350, `grip/carry.rs`, `files.rs`).
//!
//! **« Relire » relit le projet** (SV-240), depuis la barre, et reprend un
//! refus d'attache. Il est inactif tant qu'un appel est en vol, ou qu'un
//! geste est tenu : la scène relue remplacerait celle sur laquelle le
//! geste se calcule. Un refus de la porte du serveur partagé — le jeton, ou
//! un chemin qu'elle ne sert pas — se montre comme un refus, son statut
//! puis son corps, et sans « Relire » : rien ne le reprend.
//!
//! **Sur le serveur partagé, la fenêtre suit l'agent sans clic** (SV-276) :
//! le serveur lui notifie chaque écriture d'une autre session, et à chaque
//! image elle donne au modèle l'instant de l'horloge d'egui, auquel il dit
//! s'il faut relire (`domain/follow.rs`). Une relecture que son rythme fait
//! attendre, ou le repli, demande à egui l'image où elle partira : une
//! fenêtre immobile ne dessine pas, et une notification venue juste après
//! une relecture attendrait sinon le prochain mouvement de souris. Réduite,
//! elle ne suit rien : eframe n'appelle pas `ui`, et le serveur finit par
//! la retirer de ses abonnés ; rouverte après plus d'une minute de
//! silence, elle se réabonne en relisant (`domain/follow.rs`). En attache
//! enfant, rien n'est à suivre, et rien ne relit sans clic. Seul un geste
//! tenu retient la relecture, et le relâchement la rend : un champ de
//! l'inspecteur qui tient le clavier ne la retient pas, la fenêtre
//! laissée sur lui figerait sinon le suivi de l'agent sans limite. Il
//! reste actif sous elle, et garde ce qu'on y tape (`inspector/sheet.rs`).
//!
//! **L'export ne retient pas le montage** (SV-352) : `Exporter` ouvre un
//! panneau flottant (`export.rs`) ; le rendu lancé se suit au rythme que
//! le modèle tient de l'horloge d'egui, comme la relecture du suivi
//! (`pace.rs`), et ses appels volent hors de ceux du bureau
//! (`domain/export.rs`).
//!
//! **La lecture non plus** (SV-366) : Espace fait rendre le montage par le
//! serveur s'il ne l'a pas déjà rendu, puis le lit depuis la tête de
//! lecture, qui avance avec lui ; le lecteur décode sur ses fils
//! (`deck.rs`, `domain/playback.rs`).
//!
//! **Une fermeture attend l'écriture en vol.** Fermée au milieu de
//! l'échange, la fenêtre emporterait son client, et l'enfant serait tué
//! entre `timeline_edit` et `project_save` (`cmd/svarog-review`) : le
//! geste manquerait au fichier, que l'aperçu montrait fait. La demande de
//! fermeture est donc annulée tant qu'une écriture est en vol, puis
//! renouvelée par la fenêtre à sa réponse ; le délai de l'appel borne
//! l'attente, une écriture sans réponse rendant le serveur perdu
//! (`client.rs`). Celui d'un import compte ce que le serveur s'accorde pour
//! chaque fichier (`client/patience.rs`) : une fermeture demandée pendant
//! l'encodage d'un proxy l'attend. Une relecture en vol ne la retient pas :
//! elle n'écrit rien.

mod asks;
mod badge;
mod bar;
mod beats;
mod captions;
mod checks;
mod closing;
mod commands;
mod cuts;
mod deck;
mod dropper;
mod export;
mod extensions;
mod files;
mod forge;
mod forging;
mod frame;
mod glances;
mod grip;
mod header;
pub(super) mod help;
mod hush;
mod input;
mod inside;
mod inspector;
mod keyframes;
mod keys;
mod lanes;
mod lettering;
mod library;
mod marks;
pub(crate) mod menus;
mod meter;
mod monitor;
mod moves;
mod pace;
mod panes;
mod points;
mod preview;
mod rack;
mod retention;
mod ruler;
mod screen;
mod shapes;
mod shelves;
mod shelving;
mod stacked;
mod stills;
mod strip;
pub(crate) mod style;
mod sweep;
mod tabs;
#[cfg(test)]
mod tests;
mod tile;
mod timeline;
pub(crate) mod welcome;

use std::path::PathBuf;
use std::sync::Arc;

use crate::album::Album;
use crate::client::Link;
use crate::domain::{Dropped, ProjectPath, Review, Shelved, Shot};
use crate::picker::Picker;
use crate::shelf::Shelves;

use captions::Captioner;
use deck::Deck;
pub use deck::{Course, Feed, Player, Ranked, Tape};
use export::Exporter;
pub use export::Reveal;
use grip::Hand;
use inspector::Sheets;
use monitor::Screen;
use screen::Ask;
use timeline::Sight;

/// La fenêtre : le modèle, le client qui lui porte ses appels, le titre
/// que la fenêtre native porte déjà, et ce que la vue montre de la scène.
#[derive(Debug)]
pub struct Window {
    review: Review,
    link: Link,
    /// Une commande de titre ne part qu'au changement : répétée à chaque
    /// image, elle renommerait la fenêtre native soixante fois par seconde.
    titled: String,
    /// À la fenêtre et non au modèle : défiler et zoomer ne concernent pas
    /// le serveur, et ne lui coûtent aucun appel.
    sight: Sight,
    /// Le geste en cours et le clip choisi, à la fenêtre aussi : seule
    /// l'opération qu'un geste rend va au modèle.
    hand: Hand,
    /// Vrai si une fermeture demandée attend la réponse d'une écriture.
    closing: bool,
    /// Le dernier média que la fenêtre a fait décrire.
    chosen: Option<String>,
    /// La texture du moniteur, gardée d'une image à l'autre.
    screen: Screen,
    /// Les champs de l'inspecteur d'un calque, d'une réplique (SV-354)
    /// et d'un clip (SV-364), gardés d'une image à l'autre.
    sheets: Sheets,
    /// La langue tapée sous les pistes.
    captioner: Captioner,
    /// Les fichiers déposés dont l'import n'est pas encore parti.
    dropped: Vec<Dropped>,
    /// Le panneau d'export, ce qui y est choisi et tapé.
    exporter: Exporter,
    /// Le sélecteur de `Importer…` (SV-387) ; son choix attend comme un
    /// dépôt (`files.rs`).
    importer: Picker<()>,
    /// Le sélecteur de « Enregistrer l'image… » (SV-448, `stills.rs`).
    stills: Picker<()>,
    /// Le lecteur, et la lecture en cours (SV-366).
    deck: Deck,
    /// Le gestionnaire de fichiers, que la bibliothèque prend aussi.
    reveal: Arc<dyn Reveal>,
    /// La bibliothèque, si le binaire en a donné une (SV-390).
    shelves: Option<Shelves>,
    /// Le fichier de la bibliothèque parti à l'import, qui attend la
    /// scène relue pour être posé.
    laying: Option<Shelved>,
    /// Les images et les pics que la timeline montre (SV-395).
    album: Album,
    /// Les extensions du projet et leur onglet (SV-407, SV-408).
    extensions: Option<extensions::Lab>,
    /// Les effets que ces extensions offrent aux clips (SV-510).
    offers: crate::extension::Offers,
    /// Le dossier des affiches et le projet dont la fermeture y laisse la
    /// sienne (SV-415).
    poster: Option<(PathBuf, ProjectPath)>,
    /// Le retour à l'accueil et la fermeture à confirmer (SV-418).
    menus: commands::Menus,
    /// L'onglet « Texte » et le texte qui attend sa piste (SV-426).
    letters: lettering::Letters,
    /// L'onglet « Transitions » (SV-444).
    shapes: shapes::Shapes,
    /// L'onglet « Contrôle » et ses seuils (SV-450).
    checks: checks::Checks,
    /// L'onglet « Générer », si le binaire a prêté ses fournisseurs
    /// (SV-472).
    forge: Option<crate::forge::Forge>,
    /// Les courbes de rétention des posts du projet (SV-464).
    retention: retention::Retention,
    /// Le bloc imbriqué ouvert dans la timeline (SV-526).
    inside: inside::Inside,
}

impl Window {
    /// La fenêtre de `review`, attachée par `link`, qui montre un dossier
    /// par `reveal` et lit le montage par `player`.
    ///
    /// La fenêtre native est censée porter déjà [`Review::title`] : c'est
    /// le titre que le binaire lui donne à sa création.
    #[must_use]
    pub fn new(
        review: Review,
        link: Link,
        reveal: Arc<dyn Reveal>,
        player: Arc<dyn Player>,
    ) -> Self {
        let titled = review.title().to_owned();
        Self {
            review,
            link,
            titled,
            sight: Sight::default(),
            hand: Hand::default(),
            closing: false,
            chosen: None,
            screen: Screen::default(),
            sheets: Sheets::default(),
            captioner: Captioner::default(),
            dropped: Vec::new(),
            exporter: Exporter::new(Arc::clone(&reveal)),
            importer: Picker::system(),
            stills: Picker::system(),
            deck: Deck::new(player),
            reveal,
            shelves: None,
            laying: None,
            album: Album::new(None),
            extensions: None,
            offers: crate::extension::Offers::default(),
            poster: None,
            menus: commands::Menus::default(),
            letters: lettering::Letters::default(),
            shapes: shapes::Shapes::default(),
            checks: checks::Checks::default(),
            forge: None,
            retention: retention::Retention::default(),
            inside: inside::Inside::default(),
        }
    }

    /// Le modèle que la fenêtre mène : ce que l'hôte, ou une épreuve, lit
    /// de son état sans rien lui demander.
    #[must_use]
    pub const fn review(&self) -> &Review {
        &self.review
    }

    /// L'image que la lecture du montage montre, et son rang parmi celles
    /// de la lecture (SV-366) : ce que l'hôte, ou une épreuve, lit de la
    /// lecture sans écran.
    #[must_use]
    pub fn playing(&self) -> Option<(&Shot, u64)> {
        self.deck.still()
    }
}
