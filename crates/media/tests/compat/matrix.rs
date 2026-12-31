//! Les colonnes et les lignes du tableau de `docs/media/compatibilite.md`,
//! avec ce que chaque cellule « testé » demande à ffmpeg pour s'écrire :
//! l'encodeur, ses options — les plus rapides, la qualité n'est pas sondée.

/// Une trame à 25 i/s : la tolérance des conteneurs qui écrivent leur durée.
const FRAME: (i64, u32) = (1, 25);

/// MPEG-TS n'écrit pas sa durée : ffprobe l'estime d'après les horodatages
/// des paquets PES, où le multiplexeur groupe plusieurs trames audio — 2 930
/// octets par PES, ~180 ms à 128 kb/s. Mesuré sur deux secondes, ffmpeg
/// 9.0.1 : 1,941 s en AAC, 2,040 s en MP3, 2,000 s en Opus ; 1,824 s en MP3
/// au débit par défaut de lame.
const PES: (i64, u32) = (1, 4);

/// Une colonne : l'extension écrite, le nom que ffprobe rend
/// (`mov,mp4,m4a,3gp,3g2,mj2` pour un mp4), la tolérance sur la durée.
pub(super) struct Container {
    pub ext: &'static str,
    pub demuxer: &'static str,
    pub tolerance: (i64, u32),
}

pub(super) const MP4: Container = Container {
    ext: "mp4",
    demuxer: "mp4",
    tolerance: FRAME,
};
pub(super) const MOV: Container = Container {
    ext: "mov",
    demuxer: "mov",
    tolerance: FRAME,
};
pub(super) const MKV: Container = Container {
    ext: "mkv",
    demuxer: "matroska",
    tolerance: FRAME,
};
pub(super) const WEBM: Container = Container {
    ext: "webm",
    demuxer: "webm",
    tolerance: FRAME,
};
pub(super) const MTS: Container = Container {
    ext: "mts",
    demuxer: "mpegts",
    tolerance: PES,
};

#[derive(Debug, Clone, Copy)]
pub(super) enum Kind {
    Video,
    Audio,
}

/// Une ligne : le nom que ffprobe rend, l'encodeur que la cellule exige,
/// ses options.
pub(super) struct Codec {
    pub name: &'static str,
    pub kind: Kind,
    pub encoder: &'static str,
    pub args: &'static [&'static str],
}

const fn video(name: &'static str, encoder: &'static str, args: &'static [&'static str]) -> Codec {
    Codec {
        name,
        kind: Kind::Video,
        encoder,
        args,
    }
}

const fn audio(name: &'static str, encoder: &'static str, args: &'static [&'static str]) -> Codec {
    Codec {
        name,
        kind: Kind::Audio,
        encoder,
        args,
    }
}

pub(super) const H264: Codec = video(
    "h264",
    "libx264",
    &["-preset", "veryfast", "-pix_fmt", "yuv420p"],
);
pub(super) const HEVC: Codec = video(
    "hevc",
    "libx265",
    &["-preset", "ultrafast", "-pix_fmt", "yuv420p"],
);
pub(super) const AV1: Codec = video(
    "av1",
    "libaom-av1",
    &[
        "-usage",
        "realtime",
        "-cpu-used",
        "8",
        "-pix_fmt",
        "yuv420p",
    ],
);
// prores_ks ne connaît pas yuv420p : il choisit yuv422p10le lui-même.
pub(super) const PRORES: Codec = video("prores", "prores_ks", &[]);
pub(super) const VP9: Codec = video(
    "vp9",
    "libvpx-vp9",
    &[
        "-deadline",
        "realtime",
        "-cpu-used",
        "8",
        "-pix_fmt",
        "yuv420p",
    ],
);
pub(super) const AAC: Codec = audio("aac", "aac", &["-b:a", "128k"]);
pub(super) const MP3: Codec = audio("mp3", "libmp3lame", &["-b:a", "128k"]);
pub(super) const OPUS: Codec = audio("opus", "libopus", &[]);
pub(super) const PCM: Codec = audio("pcm_s16le", "pcm_s16le", &[]);
pub(super) const FLAC: Codec = audio("flac", "flac", &[]);
