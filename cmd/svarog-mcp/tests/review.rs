//! La fenêtre de revue attachée au vrai `svarog-mcp` : lancé en processus
//! enfant par son client (`svarog_review::attach_child`, SV-240), ou servi
//! en HTTP par l'épreuve et partagé avec l'agent (`attach_http`, ADR 0016).
//!
//! Le client y est mené comme la fenêtre le mène : d'un fil synchrone qui
//! dépose ses appels et relit ses réponses quand le client le réveille, le
//! runtime tokio tournant à côté sur un fil à lui ; il y voit les outils
//! publiés, et survit au journal d'un serveur bavard (`review/bare.rs`).
//! La fenêtre elle-même, dans un harnais `egui_kittest` (`review/shown.rs`),
//! ouvre un projet qu'un premier serveur a écrit et le laisse à l'agent
//! (`review/opening.rs`, `review/author.rs`), puis perd son serveur
//! (`review/loss.rs`). La vue timeline (SV-242) y montre le projet de test
//! que le serveur a monté (`review/montage.rs`), jugée par des littéraux et
//! par une seconde session (`review/view.rs`, `review/oracle.rs`), et
//! défile et zoome sur `fixtures::large(1_000)` sans rien redemander
//! (`review/scroll.rs`). Un geste y est écrit par le client, relu par une
//! seconde session, et compté dans le journal (`review/writing.rs`) ; puis
//! mené à la souris (`review/handles.rs`, `review/cuts.rs`), y compris
//! quand un autre client écrit ou tient le projet (`review/concurrent.rs`)
//! et quand la sauvegarde automatique ne s'écrit pas (`review/unsaved.rs`).
//! « Relire » reprend une attache que l'agent a fait refuser, une fois le
//! projet rendu (`review/reread.rs`).
//!
//! Sur le serveur partagé (`review/shared.rs`), l'agent est une session
//! brute, celle des épreuves du transport (`http/session.rs`), et le serveur
//! est lancé comme elles le lancent (`http/served.rs`) : ni l'un ni l'autre
//! n'emprunte rien à `svarog-review`. La fenêtre y voit ce que l'agent a
//! écrit sans rien ouvrir, et lui laisse le projet ouvert en partant ;
//! « Relire » n'y rouvre jamais ce que l'agent a fermé
//! (`review/shared_view.rs`) ; elle y suit sans clic ce que l'agent ouvre
//! et écrit, abonnée à la ressource du projet (`review/shared_follow.rs`).
//! Un geste y est écrit dans la session de la fenêtre et relu par une
//! seconde session de l'agent (`review/shared_gesture.rs`) ; son rognage
//! dit au serveur ce qu'il a lu, et un rognage que l'agent a précédé est
//! refusé sans rien écrire (`review/shared_seen.rs`) ; COMMAND+MAJ+B y
//! coupe toutes les pistes d'un seul `split_all`, qu'une annulation de
//! l'agent défait en un pas, et ne coupe rien quand un lien porterait la
//! coupe sur une piste verrouillée (`review/shared_cut.rs`) ; un jeton
//! refusé se dit tel que la porte l'écrit (`review/shared_door.rs`).
//! L'écran de montage y mène l'historique de l'agent par « Annuler » et
//! « Rétablir », décrit un média d'un clic, et montre du clip choisi ce que
//! l'agent relit (`review/shared_screen.rs`) ; son moniteur montre l'image
//! que l'agent obtient de `preview`, et la redemande après une écriture
//! relue (`review/shared_monitor.rs`) ; `Titre` y pose un calque que
//! l'agent relit, l'inspecteur en change le texte, la souris le déplace,
//! « Retirer » le retire et « Annuler » défait chaque écriture
//! (`review/shared_title.rs`) ; son export écrit un fichier qui dure ce que
//! dure la timeline, suivi deux fois par seconde au plus, et un export
//! annulé n'en laisse aucun (`review/shared_export.rs`) ; un fichier déposé
//! y entre au projet, un fichier hors des racines y est refusé mot pour mot,
//! et un média porté de la liste sur V1 s'y insère, qu'« Annuler » défait
//! (`review/shared_media.rs`) ; les épreuves des titres et des médias y
//! attendent la fenêtre aussi longtemps que le client attend une image
//! (`review/patience.rs`) ; une réplique de ses sous-titres corrigée dans
//! l'inspecteur est relue corrigée, les autres octet pour octet, et une fin
//! tapée avant le début est refusée par le serveur sans rien écrire
//! (`review/shared_subtitles.rs`). Suppr et Maj+Suppr y retirent le clip
//! choisi, l'inspecteur y change sa vitesse, et une piste s'y ajoute, s'y
//! tait, s'y verrouille et s'y retire, chaque pas relu par l'agent
//! (`review/shared_montage.rs`). Sous un agent qui écrit sans pause,
//! chaque relecture de la fenêtre aboutit ; ce qu'elle retarde alors des
//! appels de l'agent est un banc, ignoré par la barrière
//! (`review/contention.rs`).
//!
//! Une extension active fait servir le projet en HTTP derrière un jeton, y
//! écrit comme un agent, et la fenêtre la lance depuis son dossier
//! (`review/extension.rs`) ; l'extension d'exemple y pose un marqueur que
//! Ctrl+Z défait (`review/example.rs`).
//!
//! Espace y lit le montage que son serveur a rendu, ses images à la suite
//! et son son, et le relit sans rendu (`review/playing.rs`).
//!
//! Un bloc ouvert d'un double-clic montre au moniteur l'image de son
//! contenu, et non celle du projet au même instant (`review/inside.rs`).
//!
//! Lancée sans projet, la fenêtre montre l'accueil (SV-355) : un projet
//! qu'on y crée est écrit par son serveur et relu par une seconde session,
//! un projet qu'on y dépose s'ouvre et sa timeline se montre, et le projet
//! que l'agent écrit au même chemin n'est pas remplacé (`review/welcome.rs`).
//!
//! `just capture` écrit l'image de la fenêtre sur le projet de test, celle
//! de son export et celle de l'accueil, sans écran ni carte graphique : la
//! dernière image du harnais, rasterisée sur le processeur
//! (`review/capture.rs`, `review/paint.rs`).

// Un fichier de test est la racine de son crate : ses modules se cherchent
// à côté de lui, pas dans `review/`.
#[path = "review/agent.rs"]
mod agent;
#[path = "review/author.rs"]
mod author;
#[path = "review/bare.rs"]
mod bare;
#[path = "review/capture.rs"]
mod capture;
#[path = "review/capture_added.rs"]
mod capture_added;
#[path = "review/capture_analysis.rs"]
mod capture_analysis;
#[path = "review/capture_beats.rs"]
mod capture_beats;
#[path = "review/capture_captions.rs"]
mod capture_captions;
#[path = "review/capture_charts.rs"]
mod capture_charts;
#[path = "review/capture_checks.rs"]
mod capture_checks;
#[path = "review/capture_connectors.rs"]
mod capture_connectors;
#[path = "review/capture_cover.rs"]
mod capture_cover;
#[path = "review/capture_drops.rs"]
mod capture_drops;
#[path = "review/capture_effect_list.rs"]
mod capture_effect_list;
#[path = "review/capture_effects.rs"]
mod capture_effects;
#[path = "review/capture_extensions.rs"]
mod capture_extensions;
#[path = "review/capture_finish.rs"]
mod capture_finish;
#[path = "review/capture_follow.rs"]
mod capture_follow;
#[path = "review/capture_fusion.rs"]
mod capture_fusion;
#[path = "review/capture_generate.rs"]
mod capture_generate;
#[path = "review/capture_grading.rs"]
mod capture_grading;
#[path = "review/capture_guide.rs"]
mod capture_guide;
#[path = "review/capture_hand.rs"]
mod capture_hand;
#[path = "review/capture_hush.rs"]
mod capture_hush;
#[path = "review/capture_keys.rs"]
mod capture_keys;
#[path = "review/capture_made.rs"]
mod capture_made;
#[path = "review/capture_manager.rs"]
mod capture_manager;
#[path = "review/capture_master.rs"]
mod capture_master;
#[path = "review/capture_mix.rs"]
mod capture_mix;
#[path = "review/capture_motion.rs"]
mod capture_motion;
#[path = "review/capture_multicam.rs"]
mod capture_multicam;
#[path = "review/capture_nest.rs"]
mod capture_nest;
#[path = "review/capture_networks.rs"]
mod capture_networks;
#[path = "review/capture_outlet.rs"]
mod capture_outlet;
#[path = "review/capture_passages.rs"]
mod capture_passages;
#[path = "review/capture_plans.rs"]
mod capture_plans;
#[path = "review/capture_providers.rs"]
mod capture_providers;
#[path = "review/capture_publish.rs"]
mod capture_publish;
#[path = "review/capture_rig.rs"]
mod capture_rig;
#[path = "review/capture_roll.rs"]
mod capture_roll;
#[path = "review/capture_shape_list.rs"]
mod capture_shape_list;
#[path = "review/capture_shapes.rs"]
mod capture_shapes;
#[path = "review/capture_shuttle.rs"]
mod capture_shuttle;
#[path = "review/capture_sound.rs"]
mod capture_sound;
#[path = "review/capture_steady.rs"]
mod capture_steady;
#[path = "review/capture_studio.rs"]
mod capture_studio;
#[path = "review/capture_subject.rs"]
mod capture_subject;
#[path = "review/capture_subject_package.rs"]
mod capture_subject_package;
#[path = "review/capture_tabs.rs"]
mod capture_tabs;
#[path = "review/capture_text.rs"]
mod capture_text;
#[path = "review/capture_timeline.rs"]
mod capture_timeline;
#[path = "review/capture_timing.rs"]
mod capture_timing;
#[path = "review/capture_title.rs"]
mod capture_title;
#[path = "review/capture_titles.rs"]
mod capture_titles;
#[path = "review/capture_tool_form.rs"]
mod capture_tool_form;
#[path = "review/capture_tracks.rs"]
mod capture_tracks;
#[path = "review/capture_transform.rs"]
mod capture_transform;
#[path = "review/capture_trials.rs"]
mod capture_trials;
#[path = "review/capture_unmixed.rs"]
mod capture_unmixed;
#[path = "review/capture_voice.rs"]
mod capture_voice;
#[path = "review/capture_welcome.rs"]
mod capture_welcome;
#[path = "review/capture_windows.rs"]
mod capture_windows;
#[path = "review/capture_write.rs"]
mod capture_write;
// Repris des épreuves du transport sous les noms qu'elles leur donnent :
// `served` nomme la session `crate::session::Session`, qui nomme
// `crate::client`, et tous lisent `crate::{Outcome, TIMEOUT}`. Les
// épreuves du client nu de la fenêtre cèdent donc le nom `client` et
// s'appellent `bare`.
#[expect(
    dead_code,
    reason = "les épreuves du transport emploient ce client en entier, celles-ci sa seule session"
)]
#[path = "http/client.rs"]
mod client;
#[path = "review/concurrent.rs"]
mod concurrent;
#[path = "review/contention.rs"]
mod contention;
#[path = "review/cuts.rs"]
mod cuts;
#[path = "review/drawing.rs"]
mod drawing;
#[path = "review/example.rs"]
mod example;
#[path = "review/extension.rs"]
mod extension;
#[path = "review/following.rs"]
mod following;
#[path = "review/hand.rs"]
mod hand;
#[path = "review/handles.rs"]
mod handles;
#[path = "review/hushing.rs"]
mod hushing;
#[path = "review/inside.rs"]
mod inside;
#[path = "review/kit.rs"]
mod kit;
#[path = "review/loss.rs"]
mod loss;
#[path = "review/montage.rs"]
mod montage;
#[path = "review/multicam.rs"]
mod multicam;
#[path = "review/opening.rs"]
mod opening;
#[path = "review/oracle.rs"]
mod oracle;
#[path = "review/paint.rs"]
mod paint;
#[path = "review/patience.rs"]
mod patience;
#[path = "review/plans.rs"]
mod plans;
#[path = "review/playing.rs"]
mod playing;
#[path = "review/reread.rs"]
mod reread;
#[path = "review/rereading.rs"]
mod rereading;
#[path = "review/scroll.rs"]
mod scroll;
#[expect(
    dead_code,
    reason = "les épreuves du transport y prennent aussi leur racine, celles-ci celle d'un `Site`"
)]
#[path = "http/served.rs"]
mod served;
#[expect(
    dead_code,
    reason = "les épreuves du transport y gardent aussi leur connexion, celles-ci jamais"
)]
#[path = "http/session.rs"]
mod session;
#[path = "review/shared.rs"]
mod shared;
#[path = "review/shared_cut.rs"]
mod shared_cut;
#[path = "review/shared_door.rs"]
mod shared_door;
#[path = "review/shared_export.rs"]
mod shared_export;
#[path = "review/shared_flock.rs"]
mod shared_flock;
#[path = "review/shared_follow.rs"]
mod shared_follow;
#[path = "review/shared_gesture.rs"]
mod shared_gesture;
#[path = "review/shared_media.rs"]
mod shared_media;
#[path = "review/shared_monitor.rs"]
mod shared_monitor;
#[path = "review/shared_montage.rs"]
mod shared_montage;
#[path = "review/shared_screen.rs"]
mod shared_screen;
#[path = "review/shared_seen.rs"]
mod shared_seen;
#[path = "review/shared_subtitles.rs"]
mod shared_subtitles;
#[path = "review/shared_title.rs"]
mod shared_title;
#[path = "review/shared_view.rs"]
mod shared_view;
#[path = "review/shelf.rs"]
mod shelf;
// Le faux sélecteur est un script `sh` rendu exécutable.
#[cfg(unix)]
#[path = "review/shelf_folder.rs"]
mod shelf_folder;
#[path = "review/shown.rs"]
mod shown;
#[path = "review/site.rs"]
mod site;
#[path = "review/subject_package.rs"]
mod subject_package;
#[path = "review/subjects.rs"]
mod subjects;
#[path = "review/takes.rs"]
mod takes;
#[path = "review/unsaved.rs"]
mod unsaved;
#[path = "review/view.rs"]
mod view;
#[path = "review/welcome.rs"]
mod welcome;
#[path = "review/writing.rs"]
mod writing;
#[path = "review/written.rs"]
mod written;

use std::error::Error as StdError;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use svarog_review::{ChildServer, Delivery, Link, ProjectPath, Wake, attach_child};
use tokio::runtime::{Builder, Runtime};

use site::Site;

type TestResult = Result<(), Box<dyn StdError>>;
/// Ce que rend une étape, sous le nom que `http/client.rs`,
/// `http/session.rs` et `http/served.rs` lisent.
type Outcome<T> = Result<T, Box<dyn StdError>>;

/// Au-delà, le serveur ne répond plus : l'épreuve tombe au lieu de pendre.
const PATIENCE: Duration = Duration::from_secs(10);

/// Ce que `http/client.rs` et `http/session.rs` attendent une réponse, et
/// `http/served.rs` la ligne de démarrage du serveur : le délai des
/// épreuves du transport, repris avec elles.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Le réveil de la fenêtre, remplacé par une sonnette que l'épreuve attend.
struct Bell(Sender<()>);

impl Wake for Bell {
    fn wake(&self) {
        // L'épreuve qui n'attend plus a lâché la sonnette.
        let _ = self.0.send(());
    }
}

/// Le runtime du client, arrêté sans l'attendre plus que [`PATIENCE`].
///
/// Piège : sous Windows, tokio lit la sortie d'un enfant sur un fil
/// bloquant (`process/windows.rs` de tokio 1.53.1), et un runtime lâché
/// attend ses fils bloquants sans fin. Face à un serveur figé, l'épreuve
/// tomberait sur son délai, puis pendrait à jamais en lâchant le runtime.
struct Bounded(Option<Runtime>);

impl Bounded {
    fn new() -> Result<Self, Box<dyn StdError>> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()?;
        Ok(Self(Some(runtime)))
    }

    fn runtime(&self) -> Result<&Runtime, &'static str> {
        self.0.as_ref().ok_or("runtime déjà arrêté")
    }
}

impl Drop for Bounded {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_timeout(PATIENCE);
        }
    }
}

/// Le client de la fenêtre attaché à `command`, qui journalise dans
/// `journal` et à qui la fenêtre fait lire `project`, une fois
/// `initialize` passé.
fn ready(
    command: Command,
    journal: &Path,
    project: PathBuf,
    runtime: &Bounded,
) -> Result<(Link, Receiver<()>), Box<dyn StdError>> {
    let server = ChildServer {
        command,
        journal: File::create(journal)?,
        project: ProjectPath::new(project)?,
        held: false,
        patience: PATIENCE,
    };
    let (bell, rings) = mpsc::channel();
    let mut link = attach_child(runtime.runtime()?.handle(), server, Bell(bell))?.link;
    assert_eq!(next(&mut link, &rings)?, Delivery::Ready);
    Ok((link, rings))
}

/// La réponse suivante, relue à chaque réveil comme la fenêtre la relit.
fn next(link: &mut Link, rings: &Receiver<()>) -> Result<Delivery, Box<dyn StdError>> {
    loop {
        if let Some(delivery) = link.try_recv() {
            return Ok(delivery);
        }
        rings.recv_timeout(PATIENCE)?;
    }
}
