//! Ce qu'un encodeur matériel change aux arguments d'une sortie : la part
//! vidéo — encodeur, réglage de qualité, format de pixel — et rien
//! d'autre. Comme ceux de `presets.rs`, des arguments fixés à la lettre
//! par des instantanés (`snapshots/`) ; ceux de `presets.rs` restent ce
//! qu'un poste sans encodeur matériel encode.
//!
//! Une méthode de [`HardwareEncoders`], pas de [`RenderOutput`] : le type
//! du domaine ne nomme pas ce que l'adaptateur a sondé sur le poste.

use std::ffi::OsString;

use crate::domain::{RateControl, RenderOutput, VideoCodec};

use super::HardwareEncoders;

impl HardwareEncoders {
    /// Les arguments d'encodage de `output` sur ce poste.
    ///
    /// Ceux du preset ([`OutputPreset::args`](crate::OutputPreset::args)),
    /// l'encodeur logiciel et son réglage de qualité remplacés par le
    /// premier encodeur retenu qui produit le même codec
    /// ([`HardwareEncoders::pick`]) et la table de sa famille
    /// (`encoder.rs`), quand
    /// [`prefer_hardware`](RenderOutput::prefer_hardware) est vrai et qu'il
    /// y en a un. Sinon — sans préférence, sans encodeur pour ce codec, ou
    /// pour `ProRes` — exactement ceux du preset ; une préférence que rien
    /// ne sert se dit en `info`, comme le repli de la détection
    /// (docs/INGENIERIE.md § 4.3).
    #[must_use]
    pub fn args_for(&self, output: &RenderOutput) -> Vec<OsString> {
        let encoding = output.preset.encoding();
        let picked = if output.prefer_hardware {
            self.pick(encoding.video())
        } else {
            None
        };
        if let (Some(encoder), Some(rate)) = (picked, rate_of(encoding.video())) {
            return encoding.args_with_video(encoder.video_args(rate));
        }
        if output.prefer_hardware {
            tracing::info!(
                codec = ?encoding.video(),
                "repli logiciel : aucun encodeur retenu ne produit ce codec"
            );
        }
        output.preset.args()
    }
}

/// Le réglage de qualité d'un codec logiciel ; `None` pour `ProRes`, qui
/// fixe la sienne par profil.
const fn rate_of(video: VideoCodec) -> Option<RateControl> {
    match video {
        VideoCodec::H264(rate) | VideoCodec::H265(rate) => Some(rate),
        VideoCodec::ProResProxy | VideoCodec::Ffv1 => None,
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::num::NonZeroU32;
    use std::path::PathBuf;

    use crate::domain::{AudioCodec, Container, Crf, Encoding, OutputPreset};
    use crate::hardware::HardwareEncoder;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn kbps(value: u32) -> Result<NonZeroU32, Box<dyn StdError>> {
        Ok(NonZeroU32::new(value).ok_or("débit nul")?)
    }

    fn only(encoder: HardwareEncoder) -> HardwareEncoders {
        HardwareEncoders {
            available: vec![encoder],
        }
    }

    fn output(preset: OutputPreset, prefer_hardware: bool) -> RenderOutput {
        RenderOutput {
            path: PathBuf::from("final.mp4"),
            preset,
            prefer_hardware,
            subtitles: None,
            fit: crate::Fit::Exact,
        }
    }

    fn h265_crf_pcm_mkv() -> Result<OutputPreset, Box<dyn StdError>> {
        Ok(OutputPreset::Custom(Encoding::new(
            VideoCodec::H265(RateControl::Crf(Crf::new(28)?)),
            AudioCodec::Pcm16,
            Container::Mkv,
        )?))
    }

    fn h264_bitrate_aac_mov() -> Result<OutputPreset, Box<dyn StdError>> {
        Ok(OutputPreset::Custom(Encoding::new(
            VideoCodec::H264(RateControl::BitrateKbps(kbps(8_000)?)),
            AudioCodec::Aac { kbps: kbps(128)? },
            Container::Mov,
        )?))
    }

    /// Les arguments sur une ligne, comme le journal les montre ; aucun ne
    /// porte d'espace, la ligne se relit donc sans ambiguïté.
    fn line(output: &RenderOutput, hardware: &HardwareEncoders) -> String {
        let args = hardware.args_for(output);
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
    fn without_the_preference_the_arguments_are_those_of_the_preset() -> TestResult {
        let nvenc = only(HardwareEncoder::H264Nvenc);
        for preset in [
            OutputPreset::YouTube1080p,
            OutputPreset::ProResProxy,
            h264_bitrate_aac_mov()?,
        ] {
            let software = output(preset.clone(), false);
            assert_eq!(nvenc.args_for(&software), preset.args(), "{preset:?}");
        }
        Ok(())
    }

    #[test]
    fn without_an_encoder_for_the_codec_the_arguments_are_those_of_the_preset() {
        let none = HardwareEncoders::default();
        let hevc_only = only(HardwareEncoder::HevcNvenc);
        let youtube = output(OutputPreset::YouTube1080p, true);
        assert_eq!(none.args_for(&youtube), OutputPreset::YouTube1080p.args());
        assert_eq!(
            hevc_only.args_for(&youtube),
            OutputPreset::YouTube1080p.args(),
            "un encodeur H.265 ne remplace pas libx264"
        );
        let prores = output(OutputPreset::ProResProxy, true);
        assert_eq!(
            only(HardwareEncoder::H264Nvenc).args_for(&prores),
            OutputPreset::ProResProxy.args(),
            "aucun candidat ne produit ProRes"
        );
    }

    #[test]
    fn youtube_1080p_on_nvenc_is_the_snapshot() {
        let output = output(OutputPreset::YouTube1080p, true);
        insta::assert_snapshot!(
            "youtube_1080p_nvenc",
            line(&output, &only(HardwareEncoder::H264Nvenc))
        );
    }

    #[test]
    fn youtube_1080p_on_qsv_is_the_snapshot() {
        let output = output(OutputPreset::YouTube1080p, true);
        insta::assert_snapshot!(
            "youtube_1080p_qsv",
            line(&output, &only(HardwareEncoder::H264Qsv))
        );
    }

    #[test]
    fn youtube_1080p_on_amf_is_the_snapshot() {
        let output = output(OutputPreset::YouTube1080p, true);
        insta::assert_snapshot!(
            "youtube_1080p_amf",
            line(&output, &only(HardwareEncoder::H264Amf))
        );
    }

    #[test]
    fn youtube_1080p_on_videotoolbox_is_the_snapshot() {
        let output = output(OutputPreset::YouTube1080p, true);
        insta::assert_snapshot!(
            "youtube_1080p_videotoolbox",
            line(&output, &only(HardwareEncoder::H264Videotoolbox))
        );
    }

    #[test]
    fn a_custom_h265_crf_on_hevc_nvenc_is_the_snapshot() -> TestResult {
        let output = output(h265_crf_pcm_mkv()?, true);
        insta::assert_snapshot!(
            "custom_h265_crf_pcm_mkv_hevc_nvenc",
            line(&output, &only(HardwareEncoder::HevcNvenc))
        );
        Ok(())
    }

    #[test]
    fn a_custom_h264_bit_rate_on_nvenc_is_the_snapshot() -> TestResult {
        let output = output(h264_bitrate_aac_mov()?, true);
        insta::assert_snapshot!(
            "custom_h264_bitrate_aac_mov_nvenc",
            line(&output, &only(HardwareEncoder::H264Nvenc))
        );
        Ok(())
    }

    #[test]
    fn a_custom_h264_bit_rate_on_amf_is_the_snapshot() -> TestResult {
        let output = output(h264_bitrate_aac_mov()?, true);
        insta::assert_snapshot!(
            "custom_h264_bitrate_aac_mov_amf",
            line(&output, &only(HardwareEncoder::H264Amf))
        );
        Ok(())
    }
}
