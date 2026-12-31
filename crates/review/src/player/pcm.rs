//! Un son décodé, lu à l'échantillon près sans le parcourir (SV-469) :
//! PCM 16 bits stéréo à 48 kHz, dans un WAV que le serveur a décodé, ou
//! brut quand la fenêtre a décodé la tige.
//!
//! **Lu par position, sans curseur** : le fil du mix lit chaque voix à
//! l'instant qu'elle joue, d'un appel système par bloc, sans rien
//! allouer ; le cache du système garde les pages lues.

use std::fs::File;
use std::io;
use std::path::Path;

/// Les octets d'un échantillon stéréo en 16 bits.
pub(super) const FRAME_BYTES: usize = 4;

/// Un son décodé, ouvert.
#[derive(Debug)]
pub(super) struct Pcm {
    file: File,
    /// L'octet où commencent les échantillons.
    data: u64,
    /// Les échantillons stéréo qu'il tient.
    frames: i64,
}

impl Pcm {
    /// Le WAV de `path`, PCM 16 bits stéréo à 48 kHz.
    ///
    /// # Errors
    ///
    /// Le fichier ne s'ouvre pas, ou n'est pas un WAV de cette forme.
    pub(super) fn wav(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let mut head = [0; 12];
        read_exact_at(&file, &mut head, 0)?;
        if &head[..4] != b"RIFF" || &head[8..] != b"WAVE" {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "pas un WAV"));
        }
        let length = file.metadata()?.len();
        let mut at = 12;
        while at + 8 <= length {
            let mut chunk = [0; 8];
            read_exact_at(&file, &mut chunk, at)?;
            let size = u64::from(u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]));
            if &chunk[..4] == b"fmt " {
                shaped(&file, at + 8)?;
            } else if &chunk[..4] == b"data" {
                let data = at + 8;
                return Ok(Self::within(file, data, size.min(length - data)));
            }
            at += 8 + size + (size & 1);
        }
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "WAV sans données",
        ))
    }

    /// Le PCM brut de `path`.
    ///
    /// # Errors
    ///
    /// Le fichier ne s'ouvre pas.
    pub(super) fn raw(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        Ok(Self::within(file, 0, length))
    }

    /// `file`, ses échantillons sur `bytes` octets depuis `data`.
    fn within(file: File, data: u64, bytes: u64) -> Self {
        let frames = i64::try_from(bytes / FRAME_BYTES as u64).unwrap_or(i64::MAX);
        Self { file, data, frames }
    }

    /// Les échantillons depuis `at` posés dans `out`, autant qu'il en
    /// tient et que le son en a : rend leur nombre, zéro avant le début
    /// ou après la fin.
    pub(super) fn read(&self, at: i64, out: &mut [u8]) -> usize {
        let wanted = i64::try_from(out.len() / FRAME_BYTES).unwrap_or(0);
        let count = wanted.min(self.frames - at).max(0);
        let (Ok(first), Ok(count)) = (u64::try_from(at), usize::try_from(count)) else {
            return 0;
        };
        let bytes = &mut out[..count * FRAME_BYTES];
        let offset = self.data + first * FRAME_BYTES as u64;
        // Un fichier qu'on ne lit plus — effacé du cache, disque perdu —
        // se tait plutôt que d'arrêter le mix.
        match read_exact_at(&self.file, bytes, offset) {
            Ok(()) => count,
            Err(_) => 0,
        }
    }
}

/// Le bloc `fmt ` à `at` dit-il PCM entier, deux canaux, 48 kHz, 16 bits ?
fn shaped(file: &File, at: u64) -> io::Result<()> {
    let mut format = [0; 16];
    read_exact_at(file, &mut format, at)?;
    let word = |index: usize| u16::from_le_bytes([format[index], format[index + 1]]);
    let rate = u32::from_le_bytes([format[4], format[5], format[6], format[7]]);
    if word(0) != 1 || word(2) != 2 || rate != 48_000 || word(14) != 16 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "WAV d'une autre forme que 16 bits stéréo à 48 kHz",
        ));
    }
    Ok(())
}

/// `out` rempli depuis l'octet `offset` de `file`, sans toucher à son
/// curseur.
fn read_exact_at(file: &File, out: &mut [u8], offset: u64) -> io::Result<()> {
    let mut done = 0;
    while done < out.len() {
        let read = read_at(file, &mut out[done..], offset + done as u64)?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        done += read;
    }
    Ok(())
}

#[cfg(unix)]
fn read_at(file: &File, out: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, out, offset)
}

#[cfg(windows)]
fn read_at(file: &File, out: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, out, offset)
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fs;

    use super::*;

    /// Un WAV écrit à la main, un bloc `LIST` avant les données comme
    /// ffmpeg en écrit, se lit depuis ses données, et au-delà de sa fin
    /// se tait.
    #[test]
    fn a_wav_reads_from_its_data_and_is_silent_past_its_end() -> Result<(), Box<dyn Error>> {
        let path = std::env::temp_dir().join(format!("svarog-pcm-{}.wav", std::process::id()));
        let mut wav = b"RIFF\0\0\0\0WAVE".to_vec();
        wav.extend(b"fmt \x10\0\0\0\x01\0\x02\0\x80\xbb\0\0\0\xee\x02\0\x04\0\x10\0");
        wav.extend(b"LIST\x03\0\0\0abc\0");
        wav.extend(b"data\x08\0\0\0\x01\0\x02\0\x03\0\x04\0");
        fs::write(&path, &wav)?;
        let pcm = Pcm::wav(&path)?;
        let mut out = [9; 12];
        assert_eq!(pcm.read(1, &mut out), 1);
        assert_eq!(out[..4], [3, 0, 4, 0]);
        assert_eq!(pcm.read(2, &mut out), 0);
        assert_eq!(pcm.read(-1, &mut out), 0);
        fs::remove_file(&path)?;
        Ok(())
    }
}
