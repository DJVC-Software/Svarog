//! Ce que chaque preset vaut en encodage, et ce que chaque encodage vaut
//! en arguments ffmpeg. Du code pur, fixé à la lettre par des instantanés
//! (`snapshots/`) : un argument qui bouge change ce que ffmpeg produit.
//!
//! Les arguments sont ceux de l'encodage seulement — codecs, qualité,
//! format de pixel, audio, conteneur — jamais l'entrée, le graphe de
//! filtres ni la sortie : c'est l'adaptateur (SV-079) qui les place entre
//! ses `-map` et le chemin du fichier. L'encodeur est celui du logiciel ;
//! la substitution d'un encodeur matériel et de ses réglages (`-cq` pour
//! nvenc) est celle de `hardware/args.rs`, qui remplace la part vidéo par
//! [`Encoding::args_with_video`] et garde le reste tel quel.

use std::ffi::OsString;
use std::num::NonZeroU32;

use super::{AudioCodec, Container, Crf, Encoding, OutputPreset, RateControl, VideoCodec};

mod social;

/// CRF 18 : le seuil sous lequel x264 ne laisse plus de perte visible,
/// cinq crans sous sa valeur par défaut (23), pour un fichier environ deux
/// fois plus gros. `YouTube` réencode tout ce qu'il reçoit : ce qui compte
/// est que l'envoi n'ajoute aucune perte, pas sa taille. En qualité
/// constante, aucun débit à deviner selon le contenu, aucune deuxième
/// passe.
const CRF_18: Crf = match Crf::new(18) {
    Ok(crf) => crf,
    // Évalué à la compilation : un facteur hors bornes ici refuse le build.
    Err(_) => unreachable!(),
};

/// 192 kbit/s : au-delà de ce que `YouTube` redistribue (128 kbit/s AAC en
/// stéréo), transparent pour AAC-LC, et pour rien dans la taille du fichier
/// à côté de la vidéo.
const AAC_192: NonZeroU32 = match NonZeroU32::new(192) {
    Some(kbps) => kbps,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// `YouTube`, en 1080p comme en 4K : H.264 `libx264` à CRF 18, 4:2:0,
/// AAC 192 kbit/s, MP4 avec l'index en tête — ce que `YouTube` recommande
/// pour un envoi. La même forme en 4K plutôt que H.265 : `YouTube` accepte
/// H.264 en 2160p et réencode en VP9/AV1 quoi qu'il reçoive ; `libx265`
/// diviserait la taille par deux mais encode cinq à dix fois plus lentement
/// sur CPU, quand le budget (docs/INGENIERIE.md § 4.2, ≥ 1× temps réel en
/// 1080p sur 8 cœurs) est déjà quatre fois plus loin en 4K. L'envoi ne se
/// garde pas : sa taille coûte des minutes de téléversement, pas du disque.
/// Le CRF ne change pas avec la taille d'image : c'est une qualité par
/// pixel.
const YOUTUBE: Encoding = match Encoding::new(
    VideoCodec::H264(RateControl::Crf(CRF_18)),
    AudioCodec::Aac { kbps: AAC_192 },
    Container::Mp4,
) {
    Ok(encoding) => encoding,
    // Évalué à la compilation : une paire refusée ici refuse le build.
    Err(_) => unreachable!(),
};

/// `ProRes` proxy (`prores_ks -profile:v 0`, le plus léger des profils,
/// 45 Mbit/s en 1080p), PCM 16 bits, `QuickTime` : un fichier qu'un autre
/// logiciel de montage lit image par image sans décoder de groupe
/// d'images, et qui n'ajoute pas de perte audio. MOV parce que le muxer MP4
/// de ffmpeg refuse `ProRes` — la paire que [`Encoding::new`] refuse.
const PRORES_PROXY: Encoding =
    match Encoding::new(VideoCodec::ProResProxy, AudioCodec::Pcm16, Container::Mov) {
        Ok(encoding) => encoding,
        // Évalué à la compilation : une paire refusée ici refuse le build.
        Err(_) => unreachable!(),
    };

impl OutputPreset {
    /// La table : ce que la forme vaut en encodage. `Custom` vaut le sien.
    #[must_use]
    pub fn encoding(&self) -> Encoding {
        match self {
            Self::YouTube1080p | Self::YouTube2160p => YOUTUBE,
            Self::ProResProxy => PRORES_PROXY,
            Self::TikTok | Self::Reels | Self::Shorts | Self::Square1080 => social::SOCIAL,
            Self::Custom(encoding) => *encoding,
        }
    }

    /// Les arguments d'encodage de ffmpeg pour cette forme : ceux de
    /// [`Encoding::args`] sur [`OutputPreset::encoding`].
    #[must_use]
    pub fn args(&self) -> Vec<OsString> {
        self.encoding().args()
    }
}

impl Encoding {
    /// `-c:v <encodeur> [-crf N | -b:v Nk | -profile:v 0] -pix_fmt <fmt>
    /// -c:a <codec> [-b:a Nk] [-movflags +faststart] -f <muxer>`.
    ///
    /// Ni entrée, ni graphe, ni sortie : l'adaptateur les met autour.
    #[must_use]
    pub fn args(&self) -> Vec<OsString> {
        self.args_with_video(self.video().args())
    }

    /// Les mêmes arguments, la part vidéo remplacée par `video` : ce que
    /// la substitution d'un encodeur matériel (`hardware/args.rs`)
    /// assemble, l'audio et le conteneur restant ceux du preset.
    pub(crate) fn args_with_video(&self, video: Vec<String>) -> Vec<OsString> {
        let mut args: Vec<OsString> = Vec::with_capacity(16);
        args.extend(video.into_iter().map(OsString::from));
        args.extend(self.audio().args().into_iter().map(OsString::from));
        args.extend(self.container().args().iter().map(OsString::from));
        args
    }
}

impl VideoCodec {
    /// `-c:v <encodeur> <qualité> -pix_fmt <fmt>`. `yuv420p` est le seul
    /// sous-échantillonnage que `YouTube` et tout lecteur acceptent : sans
    /// lui, x264 garderait le 4:2:2 ou le 4:4:4 d'une source et le
    /// fichier ne se lirait pas partout. `ProRes` porte du 4:2:2 10 bits ;
    /// `prores_ks` le choisit seul, l'écrire garde la ligne rejouable.
    fn args(self) -> Vec<String> {
        let (encoder, quality, pix_fmt) = match self {
            Self::H264(rate) => ("libx264", rate.args(), "yuv420p"),
            Self::H265(rate) => ("libx265", rate.args(), "yuv420p"),
            Self::ProResProxy => (
                "prores_ks",
                vec!["-profile:v".into(), "0".into()],
                "yuv422p10le",
            ),
            Self::Ffv1 => ("ffv1", Vec::new(), "bgra"),
        };
        let mut args = vec!["-c:v".to_owned(), encoder.to_owned()];
        args.extend(quality);
        args.extend(["-pix_fmt", pix_fmt].map(String::from));
        args
    }
}

impl RateControl {
    /// `-crf N` ou `-b:v Nk`.
    fn args(self) -> Vec<String> {
        match self {
            Self::Crf(crf) => vec!["-crf".to_owned(), crf.value().to_string()],
            Self::BitrateKbps(kbps) => vec!["-b:v".to_owned(), format!("{kbps}k")],
        }
    }
}

impl AudioCodec {
    /// `-c:a aac -b:a Nk` ou `-c:a pcm_s16le` : partagés avec l'essai du
    /// master (`ffmpeg/master.rs`), qui encode le son seul.
    pub(crate) fn args(self) -> Vec<String> {
        match self {
            Self::Aac { kbps } => {
                vec![
                    "-c:a".into(),
                    "aac".into(),
                    "-b:a".into(),
                    format!("{kbps}k"),
                ]
            }
            Self::Pcm16 => vec!["-c:a".into(), "pcm_s16le".into()],
        }
    }
}

impl Container {
    /// `-f <muxer>`, précédé de `-movflags +faststart` pour MP4 et MOV :
    /// l'index (`moov`) en tête du fichier, pour qu'un lecteur — ou
    /// `YouTube` pendant le téléversement — commence à lire avant d'avoir
    /// tout reçu ; ffmpeg le paie d'une seconde écriture du fichier à la
    /// fin. Matroska n'a pas d'index à déplacer et ignore l'option : on ne
    /// la lui donne pas. `-f` parce que c'est le preset qui dit le
    /// conteneur, pas l'extension du chemin.
    const fn args(self) -> &'static [&'static str] {
        match self {
            Self::Mp4 => &["-movflags", "+faststart", "-f", "mp4"],
            Self::Mov => &["-movflags", "+faststart", "-f", "mov"],
            Self::Mkv => &["-f", "matroska"],
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn kbps(value: u32) -> Result<NonZeroU32, Box<dyn StdError>> {
        Ok(NonZeroU32::new(value).ok_or("débit nul")?)
    }

    /// Les arguments sur une ligne, comme le journal les montre ; aucun ne
    /// porte d'espace, la ligne se relit donc sans ambiguïté.
    fn line(preset: &OutputPreset) -> String {
        let args = preset.args();
        assert!(
            args.iter()
                .all(|arg| !arg.to_string_lossy().contains(char::is_whitespace)),
            "un argument avec une espace se relirait comme deux : {args:?}"
        );
        args.iter()
            .map(|arg| arg.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn youtube_1080p_arguments_are_the_snapshot() {
        insta::assert_snapshot!("youtube_1080p", line(&OutputPreset::YouTube1080p));
    }

    #[test]
    fn youtube_2160p_arguments_are_the_snapshot() {
        insta::assert_snapshot!("youtube_2160p", line(&OutputPreset::YouTube2160p));
    }

    #[test]
    fn prores_proxy_arguments_are_the_snapshot() {
        insta::assert_snapshot!("prores_proxy", line(&OutputPreset::ProResProxy));
    }

    #[test]
    fn a_custom_h265_crf_pcm_mkv_encoding_has_no_faststart() -> TestResult {
        let preset = OutputPreset::Custom(Encoding::new(
            VideoCodec::H265(RateControl::Crf(Crf::new(28)?)),
            AudioCodec::Pcm16,
            Container::Mkv,
        )?);
        insta::assert_snapshot!("custom_h265_crf_pcm_mkv", line(&preset));
        Ok(())
    }

    #[test]
    fn a_custom_h264_bit_rate_aac_mov_encoding_names_the_rates() -> TestResult {
        let preset = OutputPreset::Custom(Encoding::new(
            VideoCodec::H264(RateControl::BitrateKbps(kbps(8_000)?)),
            AudioCodec::Aac { kbps: kbps(128)? },
            Container::Mov,
        )?);
        insta::assert_snapshot!("custom_h264_bitrate_aac_mov", line(&preset));
        Ok(())
    }

    #[test]
    fn the_table_holds_the_values_of_the_ticket() -> TestResult {
        // Les valeurs du ticket, pas les constantes que le code lit.
        let youtube = OutputPreset::YouTube1080p.encoding();
        assert_eq!(
            youtube.video(),
            VideoCodec::H264(RateControl::Crf(Crf::new(18)?))
        );
        assert_eq!(youtube.audio(), AudioCodec::Aac { kbps: kbps(192)? });
        assert_eq!(youtube.container(), Container::Mp4);
        assert_eq!(
            OutputPreset::YouTube2160p.encoding(),
            youtube,
            "la taille d'image est l'affaire du graphe, pas de l'encodage"
        );
        let prores = OutputPreset::ProResProxy.encoding();
        assert_eq!(prores.video(), VideoCodec::ProResProxy);
        assert_eq!(prores.audio(), AudioCodec::Pcm16);
        assert_eq!(prores.container(), Container::Mov);
        let custom = Encoding::new(
            VideoCodec::H264(RateControl::Crf(Crf::new(23)?)),
            AudioCodec::Pcm16,
            Container::Mkv,
        )?;
        assert_eq!(OutputPreset::Custom(custom).encoding(), custom);
        Ok(())
    }

    #[test]
    fn ffv1_keeps_the_alpha_in_matroska_only() -> TestResult {
        let lossless = Encoding::new(VideoCodec::Ffv1, AudioCodec::Pcm16, Container::Mkv)?;
        assert_eq!(
            line(&OutputPreset::Custom(lossless)),
            "-c:v ffv1 -pix_fmt bgra -c:a pcm_s16le -f matroska"
        );
        assert!(VideoCodec::Ffv1.keeps_alpha());
        assert!(!VideoCodec::ProResProxy.keeps_alpha());
        for container in [Container::Mp4, Container::Mov] {
            let refused = Encoding::new(VideoCodec::Ffv1, AudioCodec::Pcm16, container);
            assert!(refused.is_err(), "FFV1 en {container:?}");
        }
        Ok(())
    }
}
