//! `svarog render <projet> --out <fichier> --preset <forme>` : rendre un
//! projet sans agent dans la boucle (SV-172).
//!
//! Le projet est relu du disque (`project::load`), sa timeline et son index
//! de médias deviennent une [`RenderJob`], et celle-ci part dans la file de
//! rendu (SV-080) que `engine.rs` construit sur le ffmpeg du poste. La CLI
//! ne réécrit ni le lancement, ni le suivi, ni l'arrêt : c'est le même
//! chemin que le serveur MCP emprunte (SV-152), à la concurrence 1 et pour
//! un seul rendu.
//!
//! **La commande attend son rendu.** Elle interroge la file toutes les
//! [`POLL`] et n'en sort qu'à l'état terminal : fini, échoué, annulé. C'est
//! cette attente qui rend l'annulation propre — la file, elle, demande
//! l'arrêt sans jamais joindre, et un processus abandonné laisserait sa
//! sortie partielle derrière lui.
//!
//! **Ctrl-C annule.** Le gestionnaire posé par `engine.rs` appelle
//! `RenderQueue::cancel`, l'adaptateur s'arrête entre deux blocs, efface la
//! sortie partielle, et la file consigne `Cancelled` — que la table des
//! codes rend en 4 (`error.rs`). C'est la **seule** voie d'arrêt : ffmpeg
//! a son propre groupe de processus (`platform::process`), si bien que le
//! signal de la console ne l'atteint pas et ne peut pas le faire mourir
//! d'un échec d'encodage — le code 3 — pendant que le drapeau d'annulation
//! s'arme.
//!
//! **Une interruption de plus ne fait rien**, et c'est voulu : le rendu
//! s'arrête déjà, et sortir avant lui laisserait le fichier que ce ticket
//! promet d'effacer. Conséquence, écrite au jalon : passé le premier
//! Ctrl-C, le clavier ne rend plus la main — `tokio::signal` a ôté au
//! système son action par défaut pour la vie du processus.
//!
//! **La progression va sur stderr**, une barre si c'est un terminal, une
//! ligne JSON par bloc sinon (`progress.rs`) : stdout ne porte que le
//! résultat (`result.rs`), de sorte qu'un `> fichier` garde la barre à
//! l'écran. C'est la règle que le journal suit déjà (`platform::log`).
//!
//! **Ce que la commande ne publie pas.** `--loudness` : rien dans le
//! domaine ne porte de cible de normalisation (SV-084), il n'y aurait
//! rien à appeler. `--range` : le motif a changé avec SV-081 — le
//! compilateur rend désormais la fenêtre demandée, et l'option ne
//! mentirait plus. Ce qui manque n'est plus le moteur mais l'option
//! elle-même : une grammaire d'intervalle sur la ligne de commande, et
//! un refus à **nommer** dans l'aide — `RangeOffFrame`, qui veut un
//! début sur une trame et porte la trame précédente comme borne
//! reprenable ; les sous-titres incrustés se rendent sur une fenêtre
//! depuis SV-479. Sa traduction en sortie, elle, est
//! déjà faite : la table de `error.rs` est un `match` sans joker, et
//! `RangeOffFrame` y est rangé en `Exit::Input` depuis SV-081. SV-081 a
//! laissé le reste hors de son périmètre, et le journal des tickets
//! porte l'écart ; SV-152 est dans le même état pour `render_start`. `prefer_hardware` (SV-083)
//! n'a pas d'option non plus : le jalon n'en nomme aucune, et le
//! logiciel est ce que tout poste sait faire.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use svarog_platform::config::Config;
use svarog_render::{
    OutputPreset, Progress, RenderId, RenderJob, RenderOutput, RenderQueue, RenderResult,
    RenderStatus,
};

use crate::args::{Preset, RenderArgs};
use crate::error::Error;
use crate::exit::Exit;
use crate::report::Format;

use self::progress::Reporter;

mod engine;
mod progress;
mod result;

#[cfg(test)]
mod scripted;
#[cfg(test)]
mod tests;

/// Entre deux interrogations de la file.
///
/// L'adaptateur lit stderr par tranches de deux dixièmes de seconde
/// (`render/ffmpeg/follow.rs`), délai au bout duquel il rend la main pour
/// interroger l'annulation : interroger deux fois plus souvent ne retarde
/// d'aucune mesure ce que l'arrêt met à se voir.
///
/// Ce n'est pas un pas qui suivrait la progression. ffmpeg écrit ses blocs
/// quand il veut, la file ne garde que le dernier reçu, et rien n'empêche
/// deux blocs de tomber entre deux interrogations. Le dernier de tous,
/// écrit juste avant que ffmpeg ne ferme son flux, peut ainsi n'être
/// jamais vu : `RenderStatus::Done` ne porte pas de bloc, et la barre
/// s'arrête alors où la dernière lecture l'a laissée.
const POLL: Duration = Duration::from_millis(100);

/// Ce qu'un rendu terminé laisse : son fichier, son arrêt, ou son refus.
///
/// Les cinq états de la file ramenés aux trois issues qu'une commande
/// synchrone connaît ; `Queued` et `Running` n'en sont pas, ils disent
/// qu'il faut attendre.
#[derive(Debug)]
enum Outcome {
    /// Fini : le fichier écrit et ce qu'il a coûté.
    Done(RenderResult),
    /// Arrêté à la demande ; rien sur le disque.
    Cancelled,
    /// Refusé au lancement ou échoué en route.
    Failed(svarog_render::Error),
}

/// Rend le projet de `args` et rend le code de sortie de son issue.
///
/// # Errors
///
/// [`Error::Project`] si le projet ne se lit pas ; [`Error::Render`] si la
/// tâche est refusée ou si le rendu échoue ; [`Error::Binaries`] ou
/// [`Error::Runtime`] si ffmpeg ne se trouve pas ou si l'exécuteur ne
/// démarre pas ; [`Error::Output`] si stdout ou stderr ne s'écrit plus, et
/// [`Error::RenderLost`] si la file oublie le rendu qu'on attend.
///
/// Sur ces deux derniers chemins **le rendu en cours est abandonné sans
/// être attendu** : le `Drop` de la file demande son arrêt et ne joint
/// pas, l'exécuteur tombe derrière elle et le processus meurt avec lui,
/// si bien que l'adaptateur n'a pas la main pour effacer ce qu'il avait
/// écrit. La sortie partielle peut donc rester — c'est le coin sale que
/// `render/queue.rs` nomme, et non l'arrêt propre que Ctrl-C produit.
pub(crate) fn run(args: &RenderArgs, config: &Config, format: Format) -> Result<Exit, Error> {
    let job = job(args)?;
    let mut engine = engine::start(config)?;
    let id = engine.queue().submit(job);
    engine.watch(id);
    let mut reporter = Reporter::on_stderr();
    let settled = follow(engine.queue(), id, &mut reporter)?;
    reporter.finish()?;
    settled_exit(format, settled)
}

/// Le code de sortie d'une issue, son résultat écrit s'il en a un.
///
/// Séparé de [`run`] pour que le code 4 de l'annulation — le critère
/// d'acceptation de ce ticket — se juge sur l'issue que la file vient de
/// rendre après un arrêt réel, et non sur un code recopié à côté. Ctrl-C
/// ne se simulant pas ici, c'est le seul endroit où ce code peut tomber.
///
/// # Errors
///
/// [`Error::Output`] si stdout ne prend plus le résultat ;
/// [`Error::Render`] si le rendu a été refusé ou a échoué.
fn settled_exit(format: Format, settled: Outcome) -> Result<Exit, Error> {
    match settled {
        Outcome::Done(done) => {
            result::write(format, &done)?;
            Ok(Exit::Success)
        }
        Outcome::Cancelled => Ok(Exit::Interrupted),
        Outcome::Failed(source) => Err(Error::Render { source }),
    }
}

/// La tâche à soumettre : la timeline du projet, l'index de ses médias, et
/// la sortie demandée.
///
/// Aucun répertoire de reliure n'est déclaré : un projet trouve ses médias
/// par les chemins qu'il porte, relatifs à son fichier (ADR 0005). Ce que
/// le chargement rapporte d'autre — les règles que la timeline viole, les
/// médias qu'il n'a pas retrouvés — n'arrête pas le rendu ; c'est
/// `svarog project validate` (SV-173) qui les nomme, et le refus du
/// compilateur ou de ffmpeg qui les rencontre.
fn job(args: &RenderArgs) -> Result<RenderJob, Error> {
    // La CLI ne borne aucun chemin : elle travaille sous le compte de qui
    // la lance, et docs/INGENIERIE.md § 7 ne pose des racines que pour le
    // serveur MCP.
    let loaded = svarog_project::load(&args.project, &[], &svarog_project::Anywhere)?;
    let output = RenderOutput {
        path: args.out.clone(),
        preset: preset(args.preset),
        prefer_hardware: false,
        subtitles: None,
        fit: svarog_render::Fit::Exact,
    };
    let timeline = Arc::new(loaded.project.timeline);
    let media = Arc::new(loaded.project.media);
    Ok(RenderJob::new(timeline, media, output, None)?)
}

/// La forme demandée sur la ligne de commande, dans les mots du domaine.
///
/// Sans joker : un preset de plus ne compile pas sans sa traduction.
const fn preset(preset: Preset) -> OutputPreset {
    match preset {
        Preset::YouTube1080p => OutputPreset::YouTube1080p,
        Preset::YouTube2160p => OutputPreset::YouTube2160p,
        Preset::ProResProxy => OutputPreset::ProResProxy,
    }
}

/// Suit le rendu `id` jusqu'à son issue, en rapportant ce qui avance.
fn follow(queue: &RenderQueue, id: RenderId, reporter: &mut Reporter) -> Result<Outcome, Error> {
    let mut shown = Shown::default();
    loop {
        let status = queue.status(id).ok_or(Error::RenderLost)?;
        if let RenderStatus::Running(Some(block)) = &status
            && shown.advanced(*block)
        {
            reporter.show(*block)?;
        }
        if let Some(settled) = settled(status) {
            return Ok(settled);
        }
        thread::sleep(POLL);
    }
}

/// Le dernier bloc montré, et la décision de montrer le suivant.
///
/// La comptabilité est ici, et non dans la boucle : une boucle qui tient
/// son propre `shown` ne se juge que par un test qui tient le sien, et
/// deux comptabilités parallèles ne prouvent rien l'une de l'autre.
#[derive(Debug, Default)]
struct Shown(Option<Progress>);

impl Shown {
    /// Vrai si `block` dit plus que le dernier montré — un instant plus
    /// avancé —, et le retient alors comme montré.
    ///
    /// Deux interrogations d'un rendu qui n'a pas bougé portent le même
    /// bloc, et la file rend toujours le dernier reçu : sans ce test, la
    /// barre se réécrirait à l'identique.
    ///
    /// Mais surtout, ffmpeg écrit des blocs sans mesure —
    /// `out_time_us=N/A`, `speed=N/A` —, et pas seulement avant la
    /// première trame. Mesuré sur `simple_cut`, les cinq blocs d'un
    /// rendu : 25 %, 43 %, 72 %, **0 %**, 100 %. Le quatrième tombe entre
    /// les deux clips, et le domaine le rend à zéro comme il l'annonce
    /// (`render/progress/block.rs`) : le montrer ferait retomber la barre
    /// de 72 % à rien au milieu du rendu. Une progression ne recule pas :
    /// un bloc qui n'avance pas n'est pas montré.
    fn advanced(&mut self, block: Progress) -> bool {
        if self.0.is_some_and(|shown| block.out_time <= shown.out_time) {
            return false;
        }
        self.0 = Some(block);
        true
    }
}

/// L'issue de cet état, ou `None` tant qu'il peut encore changer.
///
/// Sans joker : un état de plus dans la file ne compile pas sans qu'on
/// dise s'il termine le rendu.
fn settled(status: RenderStatus) -> Option<Outcome> {
    match status {
        RenderStatus::Queued | RenderStatus::Running(_) => None,
        RenderStatus::Done(done) => Some(Outcome::Done(done)),
        RenderStatus::Cancelled => Some(Outcome::Cancelled),
        RenderStatus::Failed(source) => Some(Outcome::Failed(source)),
    }
}
