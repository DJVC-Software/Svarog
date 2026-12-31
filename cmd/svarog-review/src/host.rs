//! Ce que la fenêtre native loge : la fenêtre attachée au serveur que la
//! ligne de commande désigne, ou l'accueil (SV-355), qui l'attachera au
//! projet qu'on y choisit. L'une et l'autre reçoivent le gestionnaire de
//! fichiers du système, que le panneau d'export lance (SV-352,
//! `folder.rs`). L'une et l'autre sont la page de l'onglet Montage
//! (SV-369) : la barre des onglets les entoure. L'onglet Diffusion
//! (SV-409) relève les chiffres de Buffer sur le même runtime, en https
//! (SV-370), et y publie après avoir déposé les fichiers sur Svarog (SV-372).
//! Les fournisseurs de génération (SV-471) y appellent leurs services, leurs
//! clés au trousseau du système.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui;
use svarog_platform::paths::Paths;
use svarog_review::{
    Accounts, Analytics, Book, BufferHttps, BufferKeys, ChildServer, Converter, HttpServer, Keeps,
    Outlets, Places, Relay, SecretTool, ServedServer, SiteConfig, SiteHttps, Tabs, Trust, Vault,
    Web,
};
use tokio::runtime::Handle;

mod editing;

use editing::{Editing, project_of};

use crate::Error;
use crate::extensions::{Mount, Shelf};
use crate::private::{self, PrivateFile};
use crate::recents::Recents;
use crate::tabs::{self, TabsFile};

/// Le serveur auquel la fenêtre s'attache.
pub enum Server {
    /// Celui qu'elle lance.
    Child(ChildServer),
    /// Celui qu'elle lance en HTTP pour ses extensions (SV-407).
    Served(ServedServer),
    /// Celui que l'agent partage.
    Http(HttpServer),
    /// Aucun encore : l'accueil lancera `program` au choix d'un projet,
    /// journalisant sous `dir`, et `recents` en garde la liste.
    Welcome {
        program: PathBuf,
        dir: PathBuf,
        recents: Recents,
        outside: Vec<PathBuf>,
        mount: Mount,
    },
}

/// Ce que les onglets gardent hors du montage : leur réglage, les clés
/// Buffer, le site Svarog et les conversions ; et la bibliothèque du
/// montage (SV-390).
pub struct Pages {
    pub file: TabsFile,
    /// La bibliothèque (SV-390) et l'album de la timeline (SV-395).
    pub keeps: Keeps,
    /// L'ancien fichier des clés Buffer, que leur migration au trousseau
    /// vide (SV-495).
    pub keys: PrivateFile,
    /// L'adresse du site Svarog et la clé du PC, de l'onglet Diffusion.
    pub site: PrivateFile,
    /// Ce que Diffusion a vu, gardé d'une ouverture à l'autre (SV-416).
    pub memo: PrivateFile,
    /// Les fournisseurs branchés et les envois confirmés (SV-471), sans
    /// aucune clé : elles sont au trousseau.
    pub book: PrivateFile,
    /// Où un serveur MCP fournisseur tient son journal, et où la voix
    /// locale écrit ses WAV.
    pub work: PathBuf,
    /// Les fichiers de l'analyse de Diffusion (SV-438).
    pub places: Places,
    pub converter: Converter,
    /// Les extensions que Réglages liste, et le fichier de leur confiance.
    pub extensions: Shelf,
    /// Les extensions qu'un projet ouvert lance (SV-407).
    pub mount: Mount,
}

/// Ce que la fenêtre native loge : les onglets, la page de Montage, et les
/// fichiers où leurs réglages se gardent.
pub struct Host {
    editing: Editing,
    tabs: Tabs,
    file: TabsFile,
    site: PrivateFile,
    /// La confiance donnée aux extensions (SV-407).
    trust: PrivateFile,
    /// Les connecteurs des extensions, que Recharger relance (SV-498) et
    /// refait sur les extensions actives (SV-507).
    outlets: Outlets,
    /// Le livre des fournisseurs (SV-471).
    book: PrivateFile,
    /// Les fichiers convertis qui attendent un projet ouvert où entrer.
    pending: Vec<PathBuf>,
    /// Vrai une fois les écrans lus, à la première image (SV-456).
    screened: bool,
}

impl Pages {
    /// Les fichiers des onglets sous `dirs` (le cache pour Diffusion), et
    /// les conversions.
    pub fn new(dirs: &Paths, converter: Converter, keeps: Keeps, extensions: Shelf) -> Self {
        let (data, mount) = (&dirs.data, extensions.mount());
        Self {
            keeps,
            file: TabsFile::new(data.join(tabs::FILE)),
            keys: PrivateFile::new(data.join(private::KEYS)),
            site: PrivateFile::new(data.join(private::SITE)),
            memo: PrivateFile::new(dirs.cache.join(private::MEMO)),
            book: PrivateFile::new(data.join(private::PROVIDERS)),
            work: dirs.cache.join("fournisseurs"),
            places: Places::under(&dirs.cache, data),
            converter,
            extensions,
            mount,
        }
    }
}
impl Host {
    /// La fenêtre attachée à `server`, sur `runtime`, réveillée par `ctx` ;
    /// ou l'accueil, qui l'attachera au projet choisi ; et les onglets que
    /// `pages` règle.
    ///
    /// # Errors
    ///
    /// [`Error::Spawn`] ou [`Error::Http`] si le serveur ne se joint pas.
    pub fn new(
        runtime: &Handle,
        server: Server,
        ctx: &egui::Context,
        pages: Pages,
    ) -> Result<Self, Error> {
        let outlets = pages.extensions.outlets();
        let relay = relay(runtime, ctx).with_outlets(&outlets);
        let site = SiteConfig::read(&pages.site.read());
        let accounts = Accounts::new(relay.clone(), Arc::new(SiteHttps::new()), site);
        let mut analytics = Analytics::new(BufferKeys::default(), relay);
        let vault = Vault::new(Arc::new(SecretTool::new()), Box::new(pages.keys));
        analytics.unlock(vault);
        let shown = svarog_review::Pages {
            accounts,
            analytics,
            converter: pages.converter,
            extensions: pages.extensions.catalog,
            stash: Box::new(pages.memo),
            places: pages.places,
        };
        let mut tabs = Tabs::new(pages.file.read(), shown);
        tabs.equip(crate::providers::wired(
            runtime,
            ctx,
            &pages.book,
            pages.work,
        ));
        let mut keeps = pages.keeps;
        keeps.providers = tabs.providers();
        let project = project_of(&server);
        let editing = Editing::new(runtime, server, ctx, (keeps, pages.mount, project))?;
        Ok(Self {
            editing,
            tabs,
            file: pages.file,
            site: pages.site,
            trust: pages.extensions.trust,
            outlets,
            book: pages.book,
            pending: Vec::new(),
            screened: false,
        })
    }
}
impl eframe::App for Host {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if !std::mem::replace(&mut self.screened, true) {
            self.tabs.see_screens(crate::screens::read(frame));
        }
        self.editing.learn(&mut self.tabs);
        let editing = &mut self.editing;
        self.tabs.show(ui, |ui| match editing {
            Editing::Window(window) => {
                window.ui(ui);
                window.take_published()
            }
            Editing::Studio(studio) => {
                studio.ui(ui);
                studio.take_published()
            }
        });
        if let Some(config) = self.tabs.take_changed() {
            // Un réglage qui ne s'écrit pas reste celui de la fenêtre
            // ouverte : rien d'autre ne le lit, et la fenêtre n'a pas de
            // journal où le dire.
            let _unwritten = self.file.write(config);
        }
        // Un site qui ne s'écrit pas reste celui de la fenêtre ouverte,
        // pour la même raison.
        if let Some(Ok(site)) = self.tabs.take_site().map(SiteConfig::write) {
            let _unwritten = self.site.write(&site);
        }
        if let Some(Ok(trust)) = self.tabs.take_trust().map(Trust::write) {
            let _unwritten = self.trust.write(&trust);
        }
        if let Some(actives) = self.tabs.take_reload() {
            self.outlets.refit(&actives);
            self.tabs.replug(&self.outlets);
            self.editing.reload_extensions(actives);
        }
        if let Some(Ok(book)) = self.tabs.take_book().as_ref().map(Book::write) {
            let _unwritten = self.book.write(&book);
        }
        self.pending.extend(self.tabs.take_imports());
        if !self.pending.is_empty() && self.editing.import_files(&self.pending) {
            self.pending.clear();
        }
    }
}

/// L'heure du poste, en secondes depuis l'époque Unix ; l'époque même pour
/// une horloge d'avant elle, qui ne daterait rien de juste.
fn now() -> i64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
}

/// Les appels de Diffusion : Buffer, puis les réseaux ouverts (SV-497),
/// lancés sur `runtime`, qui réveillent la fenêtre par `ctx`.
fn relay(runtime: &Handle, ctx: &egui::Context) -> Relay {
    Relay::new(
        runtime.clone(),
        Arc::new(BufferHttps::new()),
        Arc::new(ctx.clone()),
        now,
    )
    .with_networks(Arc::new(Web::new()))
}
