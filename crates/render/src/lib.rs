//! Port `Renderer` et compilateur timeline -> `filter_complex` ffmpeg
//!
//! Voir `docs/INGENIERIE.md`. Le rendu est asynchrone, observable,
//! annulable ; le port dit cela, pas comment. [`Renderer::start`] lance une
//! [`RenderJob`] — la [`svarog_timeline::Timeline`] à rendre et le
//! [`svarog_media::MediaIndex`] qui dit où sont ses médias, tous deux en
//! `Arc` pour que l'éditeur continue pendant le rendu, la [`RenderOutput`]
//! à écrire sous un [`OutputPreset`] — une forme nommée, ou un
//! [`Encoding`] sur mesure, que [`OutputPreset::args`] traduit en
//! arguments ffmpeg —, et l'intervalle à rendre s'il y en a un — et rend
//! une [`RenderHandle`] dès que le rendu est lancé :
//! l'identifiant du rendu ([`RenderId`]) et l'attente de son issue, un
//! [`RenderResult`] ou une [`Error`]. Ce que le moteur ne saurait lancer
//! est refusé à la construction de la tâche ([`RenderJob::new`]).
//!
//! Le port est synchrone (§ 2.2) : [`ProgressSink`] reçoit chaque bloc de
//! [`Progress`] — trames, cadence et vitesse rationnelles, instant atteint,
//! [`Percent`] borné — et [`Cancel`] répond quand l'adaptateur demande s'il doit
//! s'arrêter. Les types tokio vivent derrière, dans l'adaptateur ffmpeg
//! (SV-079), qui traduit les échecs du processus vers les variantes
//! nommées que SV-088 ajoute à [`Error`], et tire chaque [`Progress`] de
//! ce que ffmpeg écrit sous `-progress` par le [`ProgressParser`].
//!
//! Ce que ffmpeg exécute est un [`FilterGraph`] (§ 2.5) : les fichiers
//! qu'il ouvre ([`Input`]), les [`FilterNode`] qui les transforment,
//! reliés par des [`Label`] typés — [`VideoLabel`], [`AudioLabel`] — que
//! [`InputIndex`] forme pour les flux d'entrée et [`Labels`] numérote pour
//! les sorties de nœud. Son `Display` est le texte de `-filter_complex`,
//! chaque valeur d'option échappée en deux niveaux. C'est [`compile()`]
//! qui le tire d'une timeline et des [`Assets`] qui disent où sont ses
//! fichiers : du code pur, fixé par instantané — pour l'heure une piste
//! vidéo de clips bout à bout, chacun joué à la vitesse qu'il porte, le
//! son de ces clips et celui des pistes audio mélangés par-dessus, les
//! calques texte des pistes `Text` posés sur l'image en `drawtext`, et
//! un refus nommé ([`Unsupported`]) pour ce que les tickets suivants du
//! jalon apportent.
//!
//! Un calque nomme sa police comme le système la nomme, quand `drawtext`
//! veut un fichier : [`FontIndex::detect`] lit une fois les polices
//! installées — le registre sous Windows, `fc-list` ailleurs — et
//! [`Assets::fonts`] la donne au compilateur, qui refuse le rendu
//! ([`Error::FontNotFound`]) plutôt que d'écrire un graphe dont ffmpeg ne
//! trouverait pas la police.
//!
//! Les sous-titres ([`Subtitles`]) ne viennent pas de la timeline, qui
//! n'en porte pas, mais de la sortie demandée : livrés à côté du fichier
//! ([`RenderOutput::sidecar_path`]) ou incrustés dans l'image
//! ([`SubtitleMode::BurnIn`]). Incrustés, le `.srt` devient un script ASS
//! au style voulu ([`srt_to_ass`], [`AssStyle`] — police, taille, marge ;
//! [`SrtDefect`] nomme ce qu'un fichier a de mal formé), que le filtre
//! `subtitles` de ffmpeg lit : [`compile()`] reçoit son chemin et pose le
//! filtre sur l'image montée.
//!
//! L'encodeur est celui du poste (§ 4.3, levier 5) : [`HardwareEncoders`]
//! sonde une fois, sur le ffmpeg que `media` a vérifié, lesquels des
//! [`HardwareEncoder`] — NVENC, Quick Sync, AMF, `VideoToolbox` —
//! encodent vraiment une trame, et [`HardwareEncoders::args_for`] les
//! substitue à l'encodeur logiciel quand la sortie le préfère
//! ([`RenderOutput::prefer_hardware`]) ; sinon, et sur un poste qui n'en a
//! aucun, les arguments sont ceux d'[`OutputPreset::args`], et le journal
//! le dit en `info`.
//!
//! L'adaptateur qui exécute tout cela est [`FfmpegRenderer`] (SV-079) :
//! il compile le graphe, l'écrit dans un fichier que `-/filter_complex`
//! lit, livre ou convertit les sous-titres de la demande, lance ffmpeg
//! par `platform::process` et suit son stderr — chaque bloc `-progress`
//! dans le [`ProgressSink`], l'annulation interrogée entre deux blocs,
//! la sortie partielle effacée quand le rendu n'aboutit pas. Il sonde le
//! poste une fois, à la construction : ses encodeurs matériels et ses
//! polices.
//!
//! Plusieurs rendus se demandent à la fois, et la [`RenderQueue`]
//! (SV-080) dit lequel tourne : [`RenderQueue::submit`] nomme la tâche et
//! rend la main, un fil par unité de concurrence la lance quand son tour
//! vient, [`RenderQueue::status`] dit où elle en est — en attente, en
//! cours avec son dernier bloc, finie, échouée, annulée
//! ([`RenderStatus`]) —, [`RenderQueue::cancel`] l'arrête et
//! [`RenderQueue::list`] les donne toutes ([`RenderEntry`]). Elle est en
//! mémoire seulement : **elle ne survit pas au redémarrage**, et les
//! identifiants qu'elle a donnés ne valent que le temps du processus.
//!
//! **Voir une trame** est un port à part (SV-082, `preview.rs`) :
//! [`FramePreview::render_frame`] rend la trame de la timeline montée à
//! un instant — calques compris —, à la largeur que [`FrameScale`] dit
//! dans le cadre du projet, et telle que le rendu entier la produirait.
//! Synchrone, sans nom, sans progression et sans fichier de sortie : rien
//! de ce que [`Renderer::start`] porte. L'adaptateur compile la fenêtre du
//! **segment** qui tient l'instant — non une fenêtre d'une trame, qui en
//! rendrait une autre (`compile/single.rs`) —, y ajoute un `select` et
//! lit la trame en RGBA brut sur la sortie du processus.
//!
//! **Montrer une trame hors du moteur** en est un autre (SV-149,
//! `picture.rs`) : [`FrameEncoder::encode`] fait d'une trame — celle de
//! l'aperçu comme celle d'un média — une [`Picture`], WebP à la meilleure
//! qualité qui tienne sous le plafond que l'appelant donne, PNG là où le
//! ffmpeg du poste n'écrit pas le WebP. Son adaptateur,
//! [`FfmpegFrameEncoder`], écrit la trame sur l'entrée d'un processus et
//! lit l'image sur sa sortie, sans fichier.
//!
//! Le domaine expose aussi un exemplaire de chaque variante d'[`Error`],
//! `fixtures::errors`, derrière la feature `fixtures` : ce sur quoi la
//! table des codes du serveur MCP se prouve exhaustive (ADR 0007).

mod compile;
mod domain;
mod effect_book;
mod ffmpeg;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod fonts;
mod graph;
mod hardware;
mod picture;
mod port;
mod preview;
mod progress;
mod queue;
mod steady;

pub use compile::{
    Assets, Mixing, Moment, Pass, Rounded, Shot, TextPlan, compile, compile_shot, moment, text_plan,
};
pub use domain::{
    AssStyle, AudioCodec, Beat, BeatLine, CaptionDress, CaptionPlan, CaptionShade, Container, Crf,
    CubeDefect, ENTRANCE_MS, Edge, Encoding, Error, FaceMetrics, Fit, GraphOutput, Mixdown,
    OutputPreset, POP_FROM, Pace, Percent, Progress, RateControl, RenderEntry, RenderFile,
    RenderId, RenderJob, RenderOutput, RenderResult, RenderStatus, Spot, SrtDefect, Stem, Streams,
    SubtitleMode, Subtitles, Unsupported, VideoCodec, caption_plan, check_cube, srt_cues,
    srt_to_ass, srt_to_ass_measured,
};
pub use effect_book::{
    Choice, DefinitionError, EffectBook, EffectDef, EffectKind, EffectRefusal, FileChoice,
    FileError, Param, ParamError, Shape, TemplateError, TransitionDef, TransitionError, ValueError,
};
pub use ffmpeg::{FfmpegFrameEncoder, FfmpegRenderer};
pub use fonts::FontIndex;
pub use graph::{
    AudioLabel, FilterGraph, FilterNode, Input, InputIndex, Label, Labels, VideoLabel,
};
pub use hardware::{HardwareEncoder, HardwareEncoders};
pub use picture::{FrameEncoder, Picture};
pub use port::{Cancel, Launch, ProgressSink, RenderHandle, Renderer};
pub use preview::{FramePreview, FrameRequest, FrameScale, Previewed, Read};
pub use progress::ProgressParser;
pub use queue::RenderQueue;
pub use steady::{Detect, FfmpegSteadier};
