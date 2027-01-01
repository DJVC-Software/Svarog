//! Fenêtre de revue : client du serveur MCP de Svarog (SV-240).
//!
//! La fenêtre ne tient aucun projet. Elle lance un `svarog-mcp` en
//! processus enfant et lui demande `project_open`, si bien que le seul
//! verrou posé sur le `.svarog` est celui du serveur ; puis
//! `project_close` dès le projet lu, pour que ce verrou ne ferme pas le
//! projet à l'agent. Ou elle joint en HTTP le serveur que l'agent partage
//! (ADR 0016), et y lit et écrit le projet que ce processus tient, sans
//! l'ouvrir s'il l'est, ni jamais le fermer.
//!
//! Ce crate dessine par egui sans savoir quelle fenêtre l'accueille : le
//! binaire `cmd/svarog-review` loge la [`Window`] dans une fenêtre eframe,
//! et les épreuves la mènent sans fenêtre. Lancé sans projet, il y loge le
//! [`Studio`] : l'accueil, puis la fenêtre du projet qu'on y choisit
//! (SV-355). Ce que la fenêtre sait de son
//! serveur est un modèle pur ([`Review`]), éprouvé sans egui ni serveur ;
//! le client MCP ([`Link`]) lui porte ses appels et lui rapporte les
//! réponses. Ce qu'une lecture du projet donne à dessiner est une
//! [`Scene`], pure elle aussi, placée en temps rationnel ; où chaque
//! instant tombe à l'écran, un [`Viewport`], seul endroit où le temps
//! devient flottant.

mod album;
mod ayrshare;
mod buffer;
mod client;
mod connector;
mod convert;
mod domain;
mod extension;
mod font;
mod forge;
mod insight;
mod look;
mod mastodon;
mod overlay;
mod picker;
mod player;
mod poster;
mod provider;
mod publish;
mod shelf;
mod split;
mod studio;
mod tabs;
mod uploadpost;
mod web;
mod window;
mod youtube;
mod zernio;

pub use buffer::{BufferError, BufferHttps, BufferKeys, Graphql, Relay, Reply};
pub use client::{
    ChildServer, HttpError, HttpServer, Link, ServeError, Served, ServedServer, ServerUrl,
    SpawnError, Spawned, UrlError, Wake, attach_child, attach_http, attach_served,
};
pub use connector::Vault;
pub use convert::Runner;
pub use domain::{
    Block, Cadence, Call, Carry, Choice, ChoiceError, Delivery, Desk, Draft, Dropped, Edit, Export,
    Exported, Extent, Fade, Format, Grip, Hold, ItemId, Lane, Launched, LayerChange, LayerOp,
    LinkId, Listing, Magnet, MediaPage, MusicSnap, Op, Order, Output, OutputError, Pace, Page,
    PathError, Phase, Piece, Pin, Placed, Playback, Played, Preview, ProjectPath, Reading, Recent,
    Reel, Refusal, RenderId, Rendering, Report, Review, Route, Row, Said, Scene, SceneError, Seen,
    Shelf, Shot, Shuttle, Sound, Spanned, Spot, Stage, Start, TimeField, Times, TrackId,
    Unimported, Unsolicited, Viewport, Watch, ZoomStep,
};
#[cfg(any(test, feature = "fixtures"))]
pub use extension::Served as ServedPackages;
pub use extension::{
    Action, Bench, CAPABILITIES, Catalog, Chart, Drawn, Found, Frame as PanelFrame, Here, MANIFEST,
    Manifest, ManifestError, Outcome, Outlets, Place, RENDER, Request, Session, Shape, Socket,
    Standing, Status, TRUST, Tone, ToolSpec, Trust, scan,
};
pub use extension::{Block as PanelBlock, Pane as ExtensionPane};
pub use extension::{
    Category as PackageCategory, DEFAULT_INDEX as DEFAULT_PACKAGE_INDEX,
    Demand as GenerationDemand, Fetch, Git, Host as GeneratorHost, HostError as GeneratorHostError,
    Index as PackageIndex, InstallError, Installed, Installer, Offered as OfferedGenerator,
    Origin as ExtensionOrigin, PackError, Package, PackageError, Packages, Packed,
    RunError as GenerationError, SVAROG, Source as ExtensionSource, generate as run_generation,
    pack as pack_packages,
};
pub use font::{FontError, SystemFont};
pub use insight::{Curves, Lessons, Places};
pub use look::apply;
pub use player::{FfmpegPlayer, Speaker};
pub use poster::keep as keep_poster;
pub use provider::{
    Ask, Billing, Book, Capability, Endpoints, ImageAsk, Kept, Keyring, KeyringError, Known, Made,
    Media, Offer, Offered, PlugRefusal, Probe, Provider, ProviderError, Providers, Reach,
    Reply as Generating, SecretTool, Server, Setup, SharedProviders, SoundAsk, Takes, Terms,
    TextAsk, Ticket, VoiceTerm, generate, local_voice, summon,
};
pub use publish::{Links, SiteConfig, SiteHttps, UploadError, Uploader, Uploading};
pub use split::{Layout, Pane, Placement, Screens, screen};
pub use studio::{Keeps, Launch, Studio};
pub use tabs::{Accounts, Analytics, Converter, Handoff, Pages, Stash, Tab, Tabs, TabsConfig};
pub use web::Web;
pub use window::{Course, Feed, Player, Ranked, Reveal, Tape, Window};
