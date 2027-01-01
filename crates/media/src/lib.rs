//! Port `Prober`/`FrameSource` et adaptateur ffmpeg : sonder, extraire, proxys
//!
//! Voir `docs/INGENIERIE.md`. La tranche média du moteur (§ 2.1) : des
//! ports disent ce que le moteur veut d'un fichier, ffmpeg y répond en
//! processus derrière des adaptateurs (§ 2.5), ce qu'ils produisent va dans
//! un cache disque sous plafond (§ 4.4), et le service d'import assemble le
//! tout sur l'index d'un projet. Rien d'ici ne connaît la timeline
//! autrement que par [`svarog_timeline::Timecode`] et
//! [`svarog_timeline::MediaId`] ; `speech` et `render` sont au-dessus.
//!
//! # Ports
//!
//! Les traits appartiennent à l'appelant (§ 2.2) : chacun dit ce que le
//! moteur veut, rien de la forme interne de l'outil qui répond, et tous
//! sont `Send + Sync` pour que le service qui les porte se garde derrière
//! un verrou depuis les binaires asynchrones.
//!
//! - [`Prober`] décrit un fichier : une [`MediaInfo`] — conteneur, durée en
//!   [`svarog_timeline::Timecode`], un [`Stream`] par flux dans l'ordre du
//!   conteneur. [`MediaInfo::new`] refuse ce que le moteur ne saurait
//!   jouer : ni image ni son, une image sans dimensions, un son sans canal.
//! - [`FrameSource`] rend l'image d'un média à un instant, dans une classe
//!   de résolution ([`FrameSize`]), en `Arc<`[`Frame`]`>` — dimensions,
//!   [`PixelFormat`], octets décodés, instant de présentation — que
//!   l'aperçu, le cache et le compositing se partagent sans la copier
//!   (§ 4.3) ; [`Frame::new`] refuse un tampon qui n'a pas la longueur de
//!   sa [`FrameLayout`].
//! - [`ProxyMaker`] écrit le proxy de travail d'une [`MediaEntry`] au
//!   chemin qu'on lui donne, et dit par [`ProxyMaker::max_height`] à
//!   quelle hauteur.
//! - [`Thumbnailer`] écrit la vignette d'une [`MediaEntry`] au chemin qu'on
//!   lui donne, et dit par [`Thumbnailer::format`] dans quel
//!   [`ThumbnailFormat`].
//!
//! Ce qui empêche un port de répondre est une [`Error`] : [`Error::NotFound`],
//! [`Error::Unreadable`], [`Error::Unsupported`] et [`Error::Timeout`] pour
//! lire, [`Error::Unwritable`] pour écrire, toutes avec le chemin ;
//! [`Error::FrameSize`], sans, quand l'adaptateur rend un autre compte
//! d'octets que la [`FrameLayout`] demandée. Un adaptateur qui écrit ne
//! laisse rien au chemin de sortie quand il échoue.
//!
//! # Adaptateurs ffmpeg
//!
//! ffmpeg est un processus derrière chaque port (§ 2.5, premier temps) :
//! tableau d'arguments, jamais de shell (§ 7), délai au-delà duquel le
//! processus est tué, ligne de commande journalisée et rejouable. Chaque
//! adaptateur bloque le fil appelant le temps du processus ; depuis une
//! tâche tokio, passer par `spawn_blocking`.
//!
//! [`FfmpegBinaries`] trouve `ffmpeg` et `ffprobe` au démarrage — dans
//! `SVAROG_FFMPEG_DIR` d'abord, puis sur le `PATH`, toujours les deux dans
//! le même répertoire —, vérifie la version (au moins [`MIN_VERSION`]) et
//! les filtres ([`REQUIRED_FILTERS`]), et garde ses catalogues de filtres
//! et d'encodeurs ; ce qui empêche de le trouver est une [`BinariesError`],
//! distincte de l'erreur du domaine. Les adaptateurs reçoivent ses chemins
//! par construction :
//!
//! - [`FfprobeProber`] : un `ffprobe` par média, sa sortie JSON convertie
//!   en [`MediaInfo`] — la cadence de `r_frame_rate`, rationnelle, la durée
//!   lue chiffre à chiffre, jamais par un `f64` (ADR 0003). Ce qu'il lit
//!   selon le conteneur et le codec : `docs/media/compatibilite.md`.
//! - [`FfmpegFrameSource`] : un `ffmpeg` par trame, RGBA brut sur stdout,
//!   la source sondée avant pour ses dimensions et sa durée — deux
//!   processus par trame, que le cache de trames (SV-181) amortira.
//! - [`FfmpegProxyMaker`] : H.264 à la hauteur d'une [`ProxyPolicy`], audio
//!   recopié ou en AAC ([`ProxyAudio`]).
//! - [`FfmpegThumbnailer`] : l'image à 10 % de la durée, ou une bande de
//!   `count` images équiréparties ([`FfmpegThumbnailer::write_strip`]), en
//!   WebP ou en PNG selon ce que ffmpeg sait encoder ([`ThumbnailFormat`]).
//! - [`FfmpegAudioExtractor`] : la piste audio d'une [`AudioSource`] — une
//!   [`MediaEntry`], ou un fichier sondé décrit à la main — dans la forme
//!   d'une [`AudioSpec`] (fréquence, canaux, [`AudioFormat`]) : la
//!   transcription veut du WAV 16 kHz mono, la synthèse rend du 48 kHz.
//! - [`FfmpegWaveformExtractor`] : un [`Peak`] — minimum, maximum, valeur
//!   efficace — par seau, sur une plage ou en entier ; [`write_peaks`] et
//!   [`read_peaks`] les font passer par le cache.
//! - [`FfmpegSceneDetector`] : les instants où une trame diffère de la
//!   précédente au moins autant qu'un [`SceneThreshold`] (0,4 par défaut),
//!   lus dans le journal du filtre `scdet`.
//! - [`FfmpegSilenceDetector`] : les intervalles où le son reste sous un
//!   [`SilenceThreshold`] (−40 dBFS pendant au moins une demi-seconde par
//!   défaut), lus dans le journal du filtre `silencedetect`, triés et
//!   réunis quand ils se touchent.
//!
//! Un adaptateur d'un autre crate qui écrit un fichier par ffmpeg —
//! l'ajustement de durée de `speech` (SV-103) — passe par
//! [`launch::produce`] : même lancement bloquant, même [`Error`] avec la
//! queue de stderr, même sortie partielle effacée.
//!
//! # Extraction d'une trame : `-ss` en deux temps
//!
//! L'instant demandé à [`FfmpegFrameSource`] — et celui de la vignette de
//! [`FfmpegThumbnailer`] — s'écrit en deux `-ss` : par l'index du conteneur
//! une seconde avant, puis en trames décodées jusqu'à l'instant. Pourquoi,
//! à quel coût, et comment les instants s'écrivent : [`FfmpegFrameSource`].
//!
//! # Identité et index
//!
//! Un média s'identifie par son contenu, pas par son chemin :
//! [`fingerprint`] calcule sa [`MediaFingerprint`] — taille, BLAKE3 du
//! premier et du dernier mébioctet ([`Digest`]) et durée sondée — sans lire
//! le fichier entier, et la même [`Error`] dit ce qui l'empêche. Le
//! [`MediaIndex`] d'un projet fait le lien avec les
//! [`svarog_timeline::MediaId`] : importer sonde, identifie et dédoublonne
//! par empreinte ; relier vérifie l'empreinte avant d'accepter un chemin ;
//! chaque [`MediaEntry`] — chemin, empreinte, [`MediaInfo`], proxy, date
//! d'import — se lit telle que la timeline la voit, en
//! [`svarog_timeline::MediaRef`].
//!
//! # Cache disque et clés
//!
//! Tout ce qui se produit va au même endroit, sous un plafond (§ 4.4) :
//! [`DiskCache`] garde sous une racine ce qu'une [`CacheKey`] désigne — un
//! média, par son empreinte, et une [`CacheCategory`] avec ses paramètres —
//! et l'appelant compose le port qui écrit avec [`DiskCache::get_or_create`].
//! La forme des clés, le provisoire `.tmp` et l'éviction : [`DiskCache`].
//!
//! # Politique de proxy
//!
//! Aperçu et transcription lisent un proxy, seul le rendu final touche la
//! source (§ 4.3). *Quand* un média en reçoit un est l'[`ImportPolicy`] du
//! service, 1080 lignes par défaut ; *comment* il est fait, la
//! [`ProxyPolicy`] de l'adaptateur, 540 lignes. Les deux se lisent
//! séparément, avec ce que [`MediaService::frame_at`] lit : [`ImportPolicy`].
//!
//! # Service d'import
//!
//! Le cas d'usage qui assemble tout cela est [`MediaService`] (§ 2.1) :
//! construit sur ses ports, le cache, l'index d'un projet et une
//! [`ImportPolicy`] ([`ServiceDeps`]), il importe — sonde, empreinte,
//! index, puis proxy et vignette selon la politique, par le cache — et rend
//! un [`ImportReport`] ; le même contenu importé deux fois est sondé et
//! identifié deux fois, garde son identifiant, et rien n'est réencodé :
//! proxy et vignette sont rendus par le cache. Il lit une entrée ou
//! toutes, rend l'image d'un média depuis son proxy, relie une entrée à un
//! fichier qui se sonde et a son contenu, et retire un média que la
//! timeline ne nomme plus ; ce qui fait échouer un import remonte dans
//! [`Error::Import`], avec le chemin. Le générateur d'identifiants arrive
//! à chaque appel : la timeline vérifie chaque identifiant contre le sien.
//! Tout bloque le fil appelant, et tout est `&mut self` : le cache ne se
//! partage pas entre fils, le service se garde derrière un verrou.
//!
//! # Journal
//!
//! Chaque opération — du service comme des adaptateurs — tourne dans un
//! span `tracing` qui porte le chemin, l'identifiant quand le service le
//! connaît, et sa durée à la fin ; chaque processus lancé laisse sa ligne
//! de commande complète en `debug`, rejouable telle quelle, puis son code
//! de sortie et sa durée, et ses dernières lignes de stderr en `warn` s'il
//! échoue. `RUST_LOG=svarog_media=debug` les montre toutes ; jamais le
//! contenu d'un fichier. L'abonné est celui du binaire, jamais posé ici.
//!
// L'exemple de bout en bout vit à part, dans la documentation du crate
// qu'il complète : `cargo test --doc` en exécute le code comme celui d'ici.
#![doc = include_str!("exemple.md")]

mod beats;
mod cache;
mod domain;
mod ffmpeg_audio;
mod ffmpeg_bin;
mod ffmpeg_frames;
mod ffprobe;
mod fingerprint;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod frame;
pub mod generated;
mod index;
mod input;
mod journal;
pub mod launch;
mod loudness;
mod port;
mod proxy;
mod scenes;
mod sequence;
mod service;
pub mod sfx;
mod silences;
mod thumbnails;
mod waveform;

pub use beats::{Beats, FfmpegBeatTracker, Surge, read_beats, write_beats};
pub use cache::{CacheCategory, CacheKey, CacheStats, DiskCache};
pub use domain::{
    AudioFormat, AudioSpec, ColorInfo, ColorRange, Digest, Error, ImageSequence, InvalidDigest,
    InvalidSceneThreshold, InvalidSilenceThreshold, MediaFingerprint, MediaInfo, SceneThreshold,
    SilenceThreshold, Stream, ThumbnailFormat,
};
pub use ffmpeg_audio::{AudioSource, FfmpegAudioExtractor};
pub use ffmpeg_bin::{
    Error as BinariesError, FfmpegBinaries, MIN_VERSION, Parts as BinariesParts, REQUIRED_FILTERS,
    Version,
};
pub use ffmpeg_frames::FfmpegFrameSource;
pub use ffprobe::FfprobeProber;
pub use fingerprint::fingerprint;
pub use frame::{Frame, FrameLayout, FrameSize, PixelFormat};
pub use index::{MediaEntry, MediaIndex, Nested, Produced, ProxyView};
pub use loudness::{FfmpegLoudnessMeter, Loudness};
pub use port::{
    AudioWriter, BeatWriter, FrameSource, LoudnessMeter, Prober, ProxyMaker, Sampling,
    SilenceDetector, Thumbnailer, WaveformWriter,
};
pub use proxy::{FfmpegProxyMaker, ProxyAudio, ProxyPolicy};
pub use scenes::FfmpegSceneDetector;
pub use sequence::is_sequence;
pub use service::{ImportPolicy, ImportReport, MediaService, ProxyRule, ServiceDeps, Thumbnail};
pub use silences::FfmpegSilenceDetector;
pub use thumbnails::FfmpegThumbnailer;
pub use waveform::{FfmpegWaveformExtractor, Peak, read_peaks, write_peaks};
