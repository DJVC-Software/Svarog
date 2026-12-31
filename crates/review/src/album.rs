//! L'album de la timeline (SV-395) : les images des bandes et les pics des
//! formes d'onde que le serveur a rendus, gardés en mémoire et sur le
//! disque, pour que la timeline les dessine sans jamais attendre.
//!
//! **Le dessin ne fait que lire.** Une image absente de la mémoire ne
//! bloque rien : la case se dessine vide, et l'album note qu'elle manque.
//! Il la cherche d'abord sur le disque, par son fil (`worker.rs`) ; ce que
//! le disque n'a pas, la fenêtre le demande au serveur à la fin de l'image
//! ([`Album::wanted`]). Ce que le serveur rend passe par le même fil, qui
//! le réduit et l'écrit, avant que la fenêtre n'en fasse une texture.
//!
//! **Un média se nomme sur le disque par son fichier, sa durée et son
//! identifiant** : l'identifiant seul est celui d'un projet, et deux
//! projets donnent le même au premier média qu'ils importent. Le dossier
//! d'un média est donc celui de ce triplet ; deux fichiers de même nom, de
//! même durée et de même rang dans deux projets partageraient leurs
//! images, ce que le serveur, qui seul tient l'empreinte, ne laisse pas
//! savoir à la fenêtre.
//!
//! **La mémoire se borne** à [`IN_MEMORY`] images, la moins récemment
//! dessinée oubliée d'abord.

mod worker;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use egui::{ColorImage, Context, TextureHandle, TextureOptions};

use svarog_timeline::Timecode;

use crate::domain::{Glance, Glanced, Medium, Peak};
use worker::{Done, Job, Kept, folder};
pub(crate) use worker::{encode_png, reduced};

/// Combien d'images la mémoire garde au plus : à 171 × 96 pixels, une
/// soixantaine de mégaoctets.
const IN_MEMORY: usize = 600;

/// Une image gardée, et l'image de la fenêtre où elle a servi la dernière
/// fois.
struct Still {
    texture: TextureHandle,
    used: u64,
}

impl fmt::Debug for Still {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Still")
            .field("texture", &self.texture.id())
            .field("used", &self.used)
            .finish()
    }
}

/// Les images et les pics que la timeline montre.
///
/// Le dessin le lit par une référence partagée : la bande des pistes passe
/// ce qu'elle montre par des références, d'une rangée à ses clips, et ce
/// que l'album note pendant le dessin — ce qui manque, l'image qui a servi
/// — reste derrière lui.
#[derive(Debug)]
pub(crate) struct Album(RefCell<Inner>);

impl Album {
    /// Un album dont le cache disque est sous `root`, ou en mémoire seule.
    pub(crate) fn new(root: Option<PathBuf>) -> Self {
        Self(RefCell::new(Inner::new(root)))
    }

    /// Au début d'une image : les médias de la scène nommés pour le disque,
    /// ce que le fil a rendu fait texture, ce que le serveur a rendu remis
    /// au fil.
    pub(crate) fn begin(&self, ctx: &Context, media: &[Medium], landed: Vec<Glanced>) {
        self.0.borrow_mut().begin(ctx, media, landed);
    }

    /// La texture de l'image `glance`, si l'album l'a ; sinon elle est
    /// notée manquante, et rien n'attend.
    pub(crate) fn still(&self, ctx: &Context, glance: &Glance) -> Option<TextureHandle> {
        self.0.borrow_mut().still(ctx, glance)
    }

    /// Les pics `glance`, si l'album les a ; sinon ils sont notés manquants.
    pub(crate) fn wave(&self, ctx: &Context, glance: &Glance) -> Option<Arc<[Peak]>> {
        match self.0.borrow_mut().heard(ctx, glance)? {
            Kept::Wave(peaks) => Some(peaks),
            _ => None,
        }
    }

    /// Les temps forts `glance` (SV-432), si l'album les a ; sinon ils sont
    /// notés manquants.
    pub(crate) fn bars(&self, ctx: &Context, glance: &Glance) -> Option<Arc<[Timecode]>> {
        match self.0.borrow_mut().heard(ctx, glance)? {
            Kept::Bars(bars) => Some(bars),
            _ => None,
        }
    }

    /// Vrai si l'album a un dossier où garder ce qu'il reçoit.
    pub(crate) fn kept(&self) -> bool {
        self.0.borrow().root.is_some()
    }

    pub(crate) fn wanted(&self) -> Vec<Glance> {
        self.0.borrow().wanted()
    }
}

/// Ce que l'album tient.
#[derive(Debug)]
struct Inner {
    root: Option<PathBuf>,
    stills: HashMap<Glance, Still>,
    /// Les pics et les temps forts, tels que le fil les a rendus.
    heard: HashMap<Glance, Kept>,
    /// Ce qui est parti au disque ou au fil, sans réponse encore.
    asked: HashSet<Glance>,
    /// Ce que le disque n'a pas : à demander au serveur.
    missing: HashSet<Glance>,
    /// Ce que le serveur a refusé : rien ne le redemande.
    refused: HashSet<Glance>,
    /// Ce qui a manqué au dessin de cette image, dans l'ordre.
    lacking: Vec<Glance>,
    /// Le dossier de chaque média, par son identifiant.
    folders: HashMap<String, String>,
    frame: u64,
    jobs: Option<Sender<Job>>,
    done: Option<Receiver<Done>>,
}

impl Inner {
    fn new(root: Option<PathBuf>) -> Self {
        Self {
            root,
            stills: HashMap::new(),
            heard: HashMap::new(),
            asked: HashSet::new(),
            missing: HashSet::new(),
            refused: HashSet::new(),
            lacking: Vec::new(),
            folders: HashMap::new(),
            frame: 0,
            jobs: None,
            done: None,
        }
    }

    fn begin(&mut self, ctx: &Context, media: &[Medium], landed: Vec<Glanced>) {
        self.frame += 1;
        self.lacking.clear();
        for medium in media {
            if !self.folders.contains_key(&medium.id) {
                self.folders.insert(medium.id.clone(), folder(medium));
            }
        }
        for (glance, seen) in landed {
            self.asked.remove(&glance);
            self.missing.remove(&glance);
            match seen {
                Ok(sight) => {
                    let file = self.file(&glance);
                    self.asked.insert(glance.clone());
                    self.send(ctx, Job::Keep(glance, sight, file));
                }
                Err(_) => {
                    self.refused.insert(glance);
                }
            }
        }
        self.receive(ctx);
    }

    fn still(&mut self, ctx: &Context, glance: &Glance) -> Option<TextureHandle> {
        let frame = self.frame;
        if let Some(still) = self.stills.get_mut(glance) {
            still.used = frame;
            return Some(still.texture.clone());
        }
        self.lack(ctx, glance);
        None
    }

    fn heard(&mut self, ctx: &Context, glance: &Glance) -> Option<Kept> {
        if let Some(kept) = self.heard.get(glance) {
            return Some(kept.clone());
        }
        self.lack(ctx, glance);
        None
    }

    fn wanted(&self) -> Vec<Glance> {
        let missing = |glance: &&Glance| self.missing.contains(*glance);
        self.lacking.iter().filter(missing).cloned().collect()
    }

    /// `glance` manque au dessin : cherché sur le disque la première fois.
    fn lack(&mut self, ctx: &Context, glance: &Glance) {
        if self.refused.contains(glance) {
            return;
        }
        self.lacking.push(glance.clone());
        if self.missing.contains(glance) || !self.asked.insert(glance.clone()) {
            return;
        }
        let file = self.file(glance);
        self.send(ctx, Job::Load(glance.clone(), file));
    }

    /// Ce que le fil a rendu depuis la dernière image.
    fn receive(&mut self, ctx: &Context) {
        let Some(done) = &self.done else {
            return;
        };
        let answers: Vec<Done> = done.try_iter().collect();
        for answer in answers {
            match answer {
                Done::Ready(glance, kept) => self.hold(ctx, glance, kept),
                Done::Missing(glance) => {
                    self.asked.remove(&glance);
                    self.missing.insert(glance);
                }
            }
        }
    }

    /// `kept` gardé en mémoire sous `glance`, la plus ancienne image
    /// oubliée au-delà du plafond.
    fn hold(&mut self, ctx: &Context, glance: Glance, kept: Kept) {
        self.asked.remove(&glance);
        match kept {
            Kept::Wave(_) | Kept::Bars(_) => {
                self.heard.insert(glance, kept);
            }
            Kept::Still { size, rgba } => {
                let image = ColorImage::from_rgba_unmultiplied(size, &rgba);
                let texture = ctx.load_texture("bande", image, TextureOptions::LINEAR);
                let used = self.frame;
                self.stills.insert(glance, Still { texture, used });
                self.forget();
            }
        }
    }

    /// La moins récemment dessinée oubliée tant que la mémoire dépasse
    /// [`IN_MEMORY`].
    fn forget(&mut self) {
        while self.stills.len() > IN_MEMORY {
            let oldest = self.stills.iter().min_by_key(|(_, still)| still.used);
            let Some(glance) = oldest.map(|(glance, _)| glance.clone()) else {
                return;
            };
            self.stills.remove(&glance);
        }
    }

    /// Le travail `job` remis au fil, lancé à la première demande.
    fn send(&mut self, ctx: &Context, job: Job) {
        if self.jobs.is_none() {
            let (jobs, inbox) = mpsc::channel();
            let (outbox, done) = mpsc::channel();
            let (ctx, root) = (ctx.clone(), self.root.clone());
            thread::spawn(move || worker::run(&inbox, &outbox, &ctx, root.as_deref()));
            self.jobs = Some(jobs);
            self.done = Some(done);
        }
        // Un fil tombé ne rend plus rien : les cases restent vides, comme
        // sans serveur, et rien d'autre ne casse.
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }

    /// Le fichier du cache disque de `glance` ; `None` sans cache, ou pour
    /// un média que la scène ne nomme pas.
    fn file(&self, glance: &Glance) -> Option<PathBuf> {
        let root = self.root.as_ref()?;
        let (media, name) = match glance {
            Glance::Still { media, at } => (media, format!("still-{}_{}.png", at.num(), at.den())),
            Glance::Wave { media, buckets } => (media, format!("wave-{buckets}.peaks")),
            Glance::Bars { media } => (media, "bars.beats".to_owned()),
            Glance::Beats { media } => (media, "every.beats".to_owned()),
        };
        Some(root.join(self.folders.get(media)?).join(name))
    }
}

#[cfg(test)]
mod tests;
