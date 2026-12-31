# Exemple

Le service sur des adaptateurs factices — ce qu'un port doit rendre,
sans ffmpeg : une 4K importée reçoit un proxy sous le cache, et le même
contenu réimporté garde son identifiant.

```
use std::path::Path;
use std::sync::Arc;

use svarog_media::{
    DiskCache, Error, Frame, FrameSize, FrameSource, ImportPolicy, MediaEntry, MediaIndex,
    MediaInfo, MediaService, Prober, ProxyMaker, ServiceDeps, Stream, ThumbnailFormat,
    Thumbnailer, FfmpegWaveformExtractor, FfmpegLoudnessMeter, FfmpegBeatTracker,
    FfmpegSilenceDetector, FfmpegAudioExtractor,
};
use svarog_timeline::{FrameRate, IdGen, Timecode};

/// Décrit tout fichier par la même sonde, faite à la main.
struct FixedProber(MediaInfo);

impl Prober for FixedProber {
    fn probe(&self, _path: &Path) -> Result<MediaInfo, Error> {
        Ok(self.0.clone())
    }
}

/// Ne décode rien : l'exemple n'a pas d'image à rendre.
struct NoFrames;

impl FrameSource for NoFrames {
    fn frame_at(&self, media: &Path, _t: Timecode, _size: FrameSize) -> Result<Arc<Frame>, Error> {
        Err(Error::Unsupported { path: media.to_path_buf(), reason: "factice".to_owned() })
    }
}

/// Écrit un fichier là où le cache le demande, comme ffmpeg le ferait.
fn write(output: &Path) -> Result<(), Error> {
    std::fs::write(output, b"factice")
        .map_err(|source| Error::Unwritable { path: output.to_path_buf(), source })
}

struct FileProxies;

impl ProxyMaker for FileProxies {
    fn max_height(&self) -> u32 {
        540
    }
    fn write_proxy(&self, _entry: &MediaEntry, output: &Path) -> Result<(), Error> {
        write(output)
    }
}

struct FileThumbnails;

impl Thumbnailer for FileThumbnails {
    fn format(&self) -> ThumbnailFormat {
        ThumbnailFormat::Png
    }
    fn write_thumbnail(&self, _entry: &MediaEntry, output: &Path) -> Result<(), Error> {
        write(output)
    }
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let root = std::env::temp_dir().join(format!("svarog-media-doc-{}", std::process::id()));
std::fs::create_dir_all(&root)?;
// L'empreinte lit les octets du fichier ; la sonde, elle, est factice.
let source = root.join("clip.mp4");
std::fs::write(&source, b"pas un vrai mp4")?;
let ultra_hd = Stream::Video {
    codec: "h264".to_owned(),
    width: 3840,
    height: 2160,
    frame_rate: FrameRate::FPS_25,
    pixel_format: "yuv420p".to_owned(),
    color: None,
};
let info = MediaInfo::new(&source, "mov,mp4".to_owned(), Timecode::new(10, 1)?, vec![ultra_hd])?;

let mut service = MediaService::new(ServiceDeps {
    prober: Arc::new(FixedProber(info)),
    frames: Arc::new(NoFrames),
    proxies: Arc::new(FileProxies),
    thumbnails: Arc::new(FileThumbnails),
    waveforms: Arc::new(FfmpegWaveformExtractor::new("ffmpeg".into(), std::time::Duration::ZERO)),
    loudness: Arc::new(FfmpegLoudnessMeter::new("ffmpeg".into(), std::time::Duration::ZERO)),
    beats: Arc::new(FfmpegBeatTracker::new("ffmpeg".into(), std::time::Duration::ZERO)),
    silences: Arc::new(FfmpegSilenceDetector::new("ffmpeg".into(), std::time::Duration::ZERO)),
    audio: Arc::new(FfmpegAudioExtractor::new("ffmpeg".into(), std::time::Duration::ZERO)),
    cache: DiskCache::new(root.join("cache"), 1 << 20)?,
    index: MediaIndex::default(),
    policy: ImportPolicy::default(),
});
let mut ids = IdGen::new();

let report = service.import(&mut ids, &source)?;
assert!(report.proxy_scheduled, "2 160 lignes : plus de 1 080");
let proxy = service.info(report.id)?.proxy.clone().ok_or("proxy absent de l'entrée")?;
assert!(proxy.starts_with(root.join("cache")) && proxy.is_file());
assert_eq!(service.import(&mut ids, &source)?.id, report.id, "même contenu, même média");
assert_eq!(service.list().len(), 1);

std::fs::remove_dir_all(&root)?;
# Ok(())
# }
```
