//! Une image à un instant, telle qu'un [`FrameSource`](crate::FrameSource)
//! la rend : dimensions, format des pixels, octets décodés, instant de
//! présentation.
//!
//! Une trame 1080p en RGBA pèse huit mébioctets, et l'aperçu, le cache et
//! le compositing se la passent de main en main. Elle ne se copie donc
//! jamais (docs/INGENIERIE.md § 3.4 et § 4.3) : [`Frame`] n'est pas `Clone`,
//! on la partage par `Arc<Frame>`, et ses octets sont un [`Bytes`] — un
//! compte de références, pas un `Vec<u8>`.
//!
//! [`Frame::new`] refuse un tampon dont la longueur n'est pas celle que
//! dictent le format et les dimensions : un adaptateur qui lit trop peu
//! d'octets d'un processus ne livre pas une trame tronquée, il livre une
//! [`Error::FrameSize`].

use std::fmt;

use bytes::Bytes;
use svarog_timeline::Timecode;

use crate::domain::Error;

/// Format des pixels d'une trame décodée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// Rouge, vert, bleu, alpha, un octet chacun, entrelacés : quatre octets
    /// par pixel. Le format de l'aperçu et du compositing.
    Rgba8,
    /// Un plan de luminance pleine résolution, puis deux plans de
    /// chrominance sous-échantillonnés 2×2 (4:2:0), un octet par
    /// échantillon : le format natif de la plupart des sources H.264 et HEVC.
    Yuv420p,
}

/// Résolution demandée à un [`FrameSource`](crate::FrameSource).
///
/// Une classe, pas des pixels : les dimensions réelles dépendent du média et
/// de la politique de l'adaptateur (proxy 540p par défaut, docs/INGENIERIE.md
/// § 4.3) et se lisent sur la [`Frame`] rendue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameSize {
    /// Résolution de la source. Seul le rendu final en a besoin.
    Native,
    /// Résolution du proxy : celle de l'aperçu et du compositing pendant le
    /// montage.
    Proxy,
    /// Vignette, pour une planche-contact ou un catalogue.
    Thumbnail,
}

/// Disposition des octets d'une trame : dimensions et format des pixels.
///
/// Sépare ce que le décodeur annonce de ce qu'il livre : [`byte_len`] est la
/// longueur que le tampon doit avoir, [`Frame::new`] la vérifie.
///
/// [`byte_len`]: FrameLayout::byte_len
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameLayout {
    /// Largeur, en pixels.
    pub width: u32,
    /// Hauteur, en pixels.
    pub height: u32,
    /// Format des pixels.
    pub format: PixelFormat,
}

impl FrameLayout {
    /// Longueur du tampon d'une trame de cette disposition, en octets.
    ///
    /// `Rgba8` : `width × height × 4`. `Yuv420p` : `width × height × 3 / 2`
    /// pour des dimensions paires ; une dimension impaire arrondit ses plans
    /// de chrominance à l'entier supérieur, comme ffmpeg.
    #[must_use]
    pub fn byte_len(self) -> usize {
        // `usize::try_from` n'échoue que sur une cible 16 bits, où une telle
        // trame ne tient de toute façon pas en mémoire ; saturer, ici comme
        // dans les produits, refuse alors tout tampon, ce qui est le bon
        // verdict — un débordement silencieux pourrait, lui, en accepter un.
        let width = usize::try_from(self.width).unwrap_or(usize::MAX);
        let height = usize::try_from(self.height).unwrap_or(usize::MAX);
        let luma = width.saturating_mul(height);
        match self.format {
            PixelFormat::Rgba8 => luma.saturating_mul(4),
            PixelFormat::Yuv420p => {
                let chroma = width.div_ceil(2).saturating_mul(height.div_ceil(2));
                luma.saturating_add(chroma.saturating_mul(2))
            }
        }
    }
}

/// Une image à un instant.
///
/// Partagée, jamais copiée : `Frame` n'est pas `Clone`. Un
/// [`FrameSource`](crate::FrameSource) la rend dans un `Arc`, et c'est
/// l'`Arc` que l'aperçu, le cache et le compositing se passent. Copier la
/// trame elle-même ne compile pas :
///
/// ```compile_fail,E0599
/// use bytes::Bytes;
/// use svarog_media::{Frame, FrameLayout, PixelFormat};
/// use svarog_timeline::Timecode;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let layout = FrameLayout { width: 2, height: 2, format: PixelFormat::Rgba8 };
/// let frame = Frame::new(layout, Bytes::from_static(&[0; 16]), Timecode::new(0, 1)?)?;
/// let copy = frame.clone();
/// # Ok(())
/// # }
/// ```
///
/// Les champs restent publics, comme ceux de [`MediaInfo`](crate::MediaInfo) ;
/// [`Frame::new`] garantit que `data` a la longueur de la disposition.
pub struct Frame {
    /// Largeur, en pixels.
    pub width: u32,
    /// Hauteur, en pixels.
    pub height: u32,
    /// Format des pixels de `data`.
    pub format: PixelFormat,
    /// Octets décodés, plans contigus dans l'ordre du format ; exactement
    /// [`FrameLayout::byte_len`] octets.
    pub data: Bytes,
    /// Instant de présentation, dans la base de temps du média.
    pub pts: Timecode,
}

impl Frame {
    /// Trame de disposition `layout` dont les octets sont `data`, présentée
    /// à `pts`.
    ///
    /// # Errors
    ///
    /// [`Error::FrameSize`] si `data` n'a pas exactement
    /// [`FrameLayout::byte_len`] octets.
    pub fn new(layout: FrameLayout, data: Bytes, pts: Timecode) -> Result<Self, Error> {
        let expected = layout.byte_len();
        if data.len() != expected {
            return Err(Error::FrameSize {
                expected,
                found: data.len(),
            });
        }
        Ok(Self {
            width: layout.width,
            height: layout.height,
            format: layout.format,
            data,
            pts,
        })
    }
}

/// `data` n'est pas déroulé : dérivé, `Debug` écrirait les huit mébioctets
/// d'une trame 1080p dans le journal. Sa longueur suffit.
impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Frame")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("format", &self.format)
            .field("data", &format_args!("{} octets", self.data.len()))
            .field("pts", &self.pts)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn layout(width: u32, height: u32, format: PixelFormat) -> FrameLayout {
        FrameLayout {
            width,
            height,
            format,
        }
    }

    /// Trame de `layout` sur `data`, à l'instant zéro.
    fn frame(
        layout: FrameLayout,
        data: &'static [u8],
    ) -> Result<Frame, Box<dyn std::error::Error>> {
        Ok(Frame::new(
            layout,
            Bytes::from_static(data),
            Timecode::new(0, 1)?,
        )?)
    }

    /// Message du refus ; une trame acceptée se lit dans l'assertion.
    fn refusal(layout: FrameLayout, data: &'static [u8]) -> String {
        frame(layout, data).map_or_else(
            |error| error.to_string(),
            |frame| format!("accepté : {frame:?}"),
        )
    }

    #[test]
    fn rgba8_takes_four_bytes_per_pixel() {
        assert_eq!(layout(1, 1, PixelFormat::Rgba8).byte_len(), 4);
        assert_eq!(layout(1920, 1080, PixelFormat::Rgba8).byte_len(), 8_294_400);
    }

    #[test]
    fn yuv420p_takes_one_and_a_half_bytes_per_pixel_on_even_dimensions() {
        assert_eq!(layout(2, 2, PixelFormat::Yuv420p).byte_len(), 6);
        assert_eq!(
            layout(1920, 1080, PixelFormat::Yuv420p).byte_len(),
            3_110_400
        );
    }

    #[test]
    fn yuv420p_rounds_chroma_planes_up_on_odd_dimensions() {
        // 3×3 : 9 de luminance, deux plans de 2×2.
        assert_eq!(layout(3, 3, PixelFormat::Yuv420p).byte_len(), 17);
        // 427×240 : 102 480 de luminance, deux plans de 214×120.
        assert_eq!(layout(427, 240, PixelFormat::Yuv420p).byte_len(), 153_840);
    }

    #[test]
    fn an_oversized_layout_saturates_and_refuses_every_buffer() {
        let rgba = layout(u32::MAX, u32::MAX, PixelFormat::Rgba8);
        assert_eq!(rgba.byte_len(), usize::MAX);
        assert_eq!(
            layout(u32::MAX, u32::MAX, PixelFormat::Yuv420p).byte_len(),
            usize::MAX
        );
        assert_eq!(
            refusal(rgba, &[]),
            format!("trame : {} octets attendus, 0 reçus", usize::MAX)
        );
    }

    #[test]
    fn new_keeps_layout_data_and_pts() -> TestResult {
        let pts = Timecode::new(1, 25)?;
        let frame = Frame::new(
            layout(2, 2, PixelFormat::Rgba8),
            Bytes::from_static(&[7; 16]),
            pts,
        )?;
        assert_eq!(
            (frame.width, frame.height, frame.format),
            (2, 2, PixelFormat::Rgba8)
        );
        assert_eq!(frame.data.as_ref(), [7; 16]);
        assert_eq!(frame.pts, pts);
        Ok(())
    }

    #[test]
    fn new_refuses_a_buffer_shorter_than_the_layout() {
        assert_eq!(
            refusal(layout(2, 2, PixelFormat::Yuv420p), &[0; 5]),
            "trame : 6 octets attendus, 5 reçus"
        );
        assert_eq!(
            refusal(layout(2, 1, PixelFormat::Rgba8), &[]),
            "trame : 8 octets attendus, 0 reçus"
        );
    }

    #[test]
    fn new_refuses_a_buffer_longer_than_the_layout() {
        assert_eq!(
            refusal(layout(2, 2, PixelFormat::Yuv420p), &[0; 7]),
            "trame : 6 octets attendus, 7 reçus"
        );
    }

    #[test]
    fn debug_gives_the_buffer_length_not_its_bytes() -> TestResult {
        let debug = format!("{:?}", frame(layout(2, 1, PixelFormat::Rgba8), &[0xAB; 8])?);
        assert!(debug.contains("data: 8 octets"), "{debug}");
        assert!(!debug.contains("b\""), "{debug}");
        Ok(())
    }
}
