//! Les encodeurs matériels candidats, et ce que chacun vaut en arguments
//! ffmpeg à la place de `libx264` ou `libx265` : l'encodeur, le réglage
//! de qualité de sa famille, le format de pixel qu'il prend. Les tables
//! sont celles de `ffmpeg -h encoder=<nom>` (ffmpeg 9) et de
//! `doc/encoders.texi` ; chaque ligne dit d'où elle vient.
//!
//! Aucun de ces encodeurs ne lit `-crf` : c'est un réglage de x264 et de
//! x265, qui adapte le quantificateur trame par trame autour d'un facteur.
//! Chaque famille a son équivalent, jamais identique — un CRF 18 ne donne
//! pas la même taille ni la même image d'un encodeur à l'autre —, et la
//! table choisit celui qui, comme le CRF, fixe une qualité sans débit à
//! deviner. Le débit, lui, est `-b:v`, une option générique de libavcodec
//! que chaque famille lit.

use std::fmt::{self, Display, Formatter};

use crate::domain::{Crf, RateControl, VideoCodec};

/// Un encodeur matériel que ffmpeg propose, par son nom dans `-c:v`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HardwareEncoder {
    /// NVIDIA NVENC, H.264.
    H264Nvenc,
    /// NVIDIA NVENC, H.265.
    HevcNvenc,
    /// Intel Quick Sync Video, H.264.
    H264Qsv,
    /// AMD Advanced Media Framework, H.264.
    H264Amf,
    /// Apple `VideoToolbox`, H.264.
    H264Videotoolbox,
}

/// La famille d'un encodeur : c'est elle qui décide du réglage de qualité
/// et du format de pixel, pas le codec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Nvenc,
    Qsv,
    Amf,
    Videotoolbox,
}

impl HardwareEncoder {
    /// Les candidats, dans l'ordre de préférence : NVENC d'abord — le plus
    /// répandu sur les postes de montage et le seul qui produit aussi du
    /// H.265 ici —, puis Intel, AMD, Apple. Un poste n'en a d'ordinaire
    /// qu'une famille.
    pub const ALL: [Self; 5] = [
        Self::H264Nvenc,
        Self::HevcNvenc,
        Self::H264Qsv,
        Self::H264Amf,
        Self::H264Videotoolbox,
    ];

    /// Le nom dans `-c:v`, tel que `ffmpeg -encoders` le liste.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::H264Nvenc => "h264_nvenc",
            Self::HevcNvenc => "hevc_nvenc",
            Self::H264Qsv => "h264_qsv",
            Self::H264Amf => "h264_amf",
            Self::H264Videotoolbox => "h264_videotoolbox",
        }
    }

    /// L'encodeur produit-il le codec de `video` ? Le réglage de qualité
    /// ne compte pas.
    pub(super) const fn produces(self, video: VideoCodec) -> bool {
        matches!(
            (self, video),
            (
                Self::H264Nvenc | Self::H264Qsv | Self::H264Amf | Self::H264Videotoolbox,
                VideoCodec::H264(_)
            ) | (Self::HevcNvenc, VideoCodec::H265(_))
        )
    }

    /// `-c:v <encodeur> <qualité de la famille> -pix_fmt <fmt>` : ce qui
    /// remplace la part vidéo de [`VideoCodec`] dans les arguments d'un
    /// encodage.
    pub(super) fn video_args(self, rate: RateControl) -> Vec<String> {
        let family = self.family();
        let mut args = vec!["-c:v".to_owned(), self.name().to_owned()];
        args.extend(family.rate_args(rate));
        args.extend(["-pix_fmt", family.pix_fmt()].map(String::from));
        args
    }

    const fn family(self) -> Family {
        match self {
            Self::H264Nvenc | Self::HevcNvenc => Family::Nvenc,
            Self::H264Qsv => Family::Qsv,
            Self::H264Amf => Family::Amf,
            Self::H264Videotoolbox => Family::Videotoolbox,
        }
    }
}

impl Display for HardwareEncoder {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl Family {
    /// Le 4:2:0 8 bits, comme `yuv420p` chez x264 : QSV ne prend que sa
    /// forme entrelacée (`nv12`, la seule 8 bits de
    /// `-h encoder=h264_qsv`), les autres lisent `yuv420p`. Le fichier
    /// porte le même sous-échantillonnage dans les deux cas.
    const fn pix_fmt(self) -> &'static str {
        match self {
            Self::Qsv => "nv12",
            Self::Nvenc | Self::Amf | Self::Videotoolbox => "yuv420p",
        }
    }

    /// Le réglage de qualité de la famille pour `rate`.
    fn rate_args(self, rate: RateControl) -> Vec<String> {
        match rate {
            RateControl::Crf(crf) => self.constant_quality_args(crf),
            RateControl::BitrateKbps(kbps) => self.bitrate_args(&format!("{kbps}k")),
        }
    }

    /// Ce que la famille a de plus proche d'un CRF.
    ///
    /// - NVENC (`-h encoder=h264_nvenc`) : `-cq` « Set target quality level
    ///   (0 to 51, 0 means automatic) for constant quality mode in VBR
    ///   rate control », d'où `-rc vbr` — « Override the preset
    ///   rate-control » — pour ne pas dépendre de ce que le preset
    ///   choisit, et `-b:v 0` pour lever les 200 kbit/s par défaut de
    ///   libavcodec (`-b`), que NVENC prendrait pour le débit moyen à
    ///   viser. `-preset p4`, « medium (default) » : le milieu de p1..p7,
    ///   écrit pour que la ligne dise sa vitesse. Un CRF 0 — sans perte
    ///   chez x264 — vaut 1 : 0 est « automatique », pas une qualité.
    /// - QSV (`doc/encoders.texi`, « Ratecontrol Method ») : « When
    ///   `global_quality` is specified, a quality-based mode is used […]
    ///   ICQ — intelligent constant quality […] global quality range is 1
    ///   to 51, with 1 being the best quality » ; un CRF 0 vaut 1, pour la
    ///   même raison.
    /// - AMF (`-h encoder=h264_amf`) : `-rc cqp` « Constant Quantization
    ///   Parameter » et `-qp_i`, `-qp_p`, `-qp_b` « (from -1 to 51) », le
    ///   même pour les trois types de trame : le mode à qualité d'AMF
    ///   (`qvbr`) veut aussi un débit, un QP fixe est ce qui s'approche
    ///   d'un CRF sans en donner.
    /// - `VideoToolbox` : `-q:v` de 1 à 100, que `videotoolboxenc.c`
    ///   divise par 100 pour `kVTCompressionPropertyKey_Quality` (sous le
    ///   drapeau `qscale` que `-q:v` pose). Apple n'expose aucun QP :
    ///   l'échelle du CRF, 0 le meilleur, s'y reporte en ligne droite,
    ///   arrondie — CRF 18 donne 65 —, bornée à 1 parce que 0 n'est pas
    ///   une qualité. La sonde (`probe.rs`) passe par ici : un poste dont
    ///   `VideoToolbox` refuse `-q:v` — les Mac Intel — n'a pas cet
    ///   encodeur plutôt qu'un rendu qui échoue.
    fn constant_quality_args(self, crf: Crf) -> Vec<String> {
        let quality = u32::from(crf.value());
        let at_least_one = quality.max(1).to_string();
        match self {
            Self::Nvenc => strings(&[
                "-preset",
                "p4",
                "-rc",
                "vbr",
                "-cq",
                &at_least_one,
                "-b:v",
                "0",
            ]),
            Self::Qsv => strings(&["-global_quality", &at_least_one]),
            Self::Amf => {
                let qp = quality.to_string();
                strings(&["-rc", "cqp", "-qp_i", &qp, "-qp_p", &qp, "-qp_b", &qp])
            }
            Self::Videotoolbox => strings(&["-q:v", &videotoolbox_quality(quality).to_string()]),
        }
    }

    /// `-b:v Nk`, l'option générique que chaque famille lit comme débit
    /// moyen — VBR chez NVENC, où `-preset p4` reste écrit et `-rc vbr`
    /// dit le mode plutôt que de le laisser au preset ; « a bitrate-based
    /// mode » chez QSV (`doc/encoders.texi`) ; CBR chez AMF, son choix
    /// quand seul un débit est donné (`amfenc_h264.c`) ; débit moyen chez
    /// `VideoToolbox`.
    fn bitrate_args(self, bitrate: &str) -> Vec<String> {
        match self {
            Self::Nvenc => strings(&["-preset", "p4", "-rc", "vbr", "-b:v", bitrate]),
            Self::Qsv | Self::Amf | Self::Videotoolbox => strings(&["-b:v", bitrate]),
        }
    }
}

/// L'échelle du CRF (0 le meilleur, 51 le pire, jamais au-delà :
/// [`Crf::new`]) reportée sur celle de `VideoToolbox` (100 le meilleur, 1
/// le pire), arrondie au plus près — 25 est le demi-diviseur, 51 le pas
/// de l'échelle — et jamais 0, qui n'est pas une qualité.
fn videotoolbox_quality(crf: u32) -> u32 {
    (((51 - crf) * 100 + 25) / 51).max(1)
}

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn every_candidate_has_a_distinct_name_and_a_display_that_is_the_name() {
        let mut names: Vec<&str> = HardwareEncoder::ALL.iter().map(|e| e.name()).collect();
        assert_eq!(
            names,
            [
                "h264_nvenc",
                "hevc_nvenc",
                "h264_qsv",
                "h264_amf",
                "h264_videotoolbox"
            ]
        );
        names.dedup();
        assert_eq!(names.len(), HardwareEncoder::ALL.len());
        assert_eq!(HardwareEncoder::H264Amf.to_string(), "h264_amf");
    }

    #[test]
    fn a_crf_of_zero_is_one_where_zero_means_automatic_and_a_qp_where_it_is_one() -> TestResult {
        let lossless = RateControl::Crf(Crf::new(0)?);
        assert_eq!(
            HardwareEncoder::H264Nvenc.video_args(lossless).join(" "),
            "-c:v h264_nvenc -preset p4 -rc vbr -cq 1 -b:v 0 -pix_fmt yuv420p"
        );
        assert_eq!(
            HardwareEncoder::H264Qsv.video_args(lossless).join(" "),
            "-c:v h264_qsv -global_quality 1 -pix_fmt nv12"
        );
        assert_eq!(
            HardwareEncoder::H264Amf.video_args(lossless).join(" "),
            "-c:v h264_amf -rc cqp -qp_i 0 -qp_p 0 -qp_b 0 -pix_fmt yuv420p"
        );
        Ok(())
    }

    #[test]
    fn the_videotoolbox_quality_runs_from_one_to_one_hundred_against_the_crf() -> TestResult {
        // Les bornes et deux points du milieu, pas la formule.
        for (crf, quality) in [(0, "100"), (18, "65"), (23, "55"), (51, "1")] {
            let args =
                HardwareEncoder::H264Videotoolbox.video_args(RateControl::Crf(Crf::new(crf)?));
            assert_eq!(
                args.join(" "),
                format!("-c:v h264_videotoolbox -q:v {quality} -pix_fmt yuv420p"),
                "CRF {crf}"
            );
        }
        Ok(())
    }
}
