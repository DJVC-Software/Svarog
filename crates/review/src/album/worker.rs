//! Le fil de l'album : tout ce qui coûte hors du fil de la fenêtre — lire un
//! fichier du cache et le décoder, réduire une image reçue, l'encoder et
//! l'écrire, effacer les plus anciennes quand le cache passe son plafond.
//!
//! **Une image se garde réduite** à [`HEIGHT`] lignes : une case de la
//! bande en montre moins, et 320 colonnes de `preview` en pèseraient cinq
//! fois plus en mémoire comme sur le disque.
//!
//! **Le cache disque se borne** (docs/INGENIERIE.md § 4.4) : toutes les
//! [`SWEEP`] écritures, le fil compte ce que le dossier pèse, et efface les
//! fichiers les plus anciennement écrits tant qu'il dépasse [`CAP`].
//! Un fichier qui ne se lit pas, ou qu'un autre format a écrit, est un
//! absent : l'image se redemande au serveur.

use std::fs;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::SystemTime;

use egui::Context;

use svarog_timeline::Timecode;

use crate::domain::{Glance, Medium, Peak, Shot, Sight};

/// La hauteur d'une image gardée.
pub(super) const HEIGHT: u32 = 96;
/// Ce que le cache disque pèse au plus : 64 Mio.
const CAP: u64 = 64 << 20;
/// Toutes combien d'écritures le plafond se vérifie.
const SWEEP: u32 = 32;

/// Ce que l'album demande au fil.
pub(super) enum Job {
    /// Lire `file` s'il est là.
    Load(Glance, Option<PathBuf>),
    /// Garder ce que le serveur a rendu : le réduire, et l'écrire en
    /// `file` s'il y a un cache disque.
    Keep(Glance, Sight, Option<PathBuf>),
}

/// Ce qu'une image ou des pics deviennent pour la fenêtre.
#[derive(Debug, Clone)]
pub(super) enum Kept {
    /// Une image réduite, RVBA ligne après ligne.
    Still {
        /// Largeur et hauteur.
        size: [usize; 2],
        /// Quatre octets par pixel.
        rgba: Vec<u8>,
    },
    /// Des pics.
    Wave(Arc<[Peak]>),
    /// Des temps forts (SV-432).
    Bars(Arc<[Timecode]>),
}

/// Ce que le fil rend à l'album.
pub(super) enum Done {
    /// Ce qu'on regardait, prêt à montrer.
    Ready(Glance, Kept),
    /// Rien sur le disque pour ce qu'on regardait.
    Missing(Glance),
}

/// Mène les travaux de `jobs` jusqu'à ce que l'album tombe ; réveille
/// `ctx` à chaque résultat.
pub(super) fn run(jobs: &Receiver<Job>, done: &Sender<Done>, ctx: &Context, root: Option<&Path>) {
    let mut writes = 0_u32;
    for job in jobs {
        let answer = match job {
            Job::Load(glance, file) => match file.as_deref().and_then(|file| load(&glance, file)) {
                Some(kept) => Done::Ready(glance, kept),
                None => Done::Missing(glance),
            },
            Job::Keep(glance, sight, file) => {
                let kept = reduce(sight);
                if let Some(file) = file {
                    writes = writes.wrapping_add(1);
                    keep(&kept, &file, root.filter(|_| writes.is_multiple_of(SWEEP)));
                }
                Done::Ready(glance, kept)
            }
        };
        if done.send(answer).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// `kept` écrit en `file`, puis le cache balayé sous `root` s'il est donné.
fn keep(kept: &Kept, file: &Path, root: Option<&Path>) {
    // Un cache qui ne s'écrit pas, ou ne se balaie pas, n'empêche pas de
    // montrer : l'image se redemandera au prochain lancement, et le
    // balayage se refera à la prochaine série d'écritures.
    let _ = store(kept, file);
    if let Some(root) = root {
        let _ = sweep(root);
    }
}

/// Ce que `file` garde pour `glance`, s'il se lit.
fn load(glance: &Glance, file: &Path) -> Option<Kept> {
    let bytes = fs::read(file).ok()?;
    match glance {
        Glance::Still { .. } => decode_png(&bytes),
        Glance::Wave { .. } => decode_peaks(&bytes),
        Glance::Bars { .. } | Glance::Beats { .. } => decode_bars(&bytes),
    }
}

/// `kept` écrit en `file`, son dossier créé.
fn store(kept: &Kept, file: &Path) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let bytes = match kept {
        Kept::Still { size, rgba } => encode_png(*size, rgba)?,
        Kept::Wave(peaks) => peaks
            .iter()
            .flat_map(|peak| [peak.min, peak.max, peak.rms])
            .flat_map(i16::to_le_bytes)
            .collect(),
        Kept::Bars(bars) => bars
            .iter()
            .flat_map(|at| {
                [
                    at.num().to_le_bytes(),
                    i64::from(at.den().get()).to_le_bytes(),
                ]
            })
            .flatten()
            .collect(),
    };
    fs::write(file, bytes)
}

/// Ce que le serveur a rendu, prêt à montrer : l'image réduite.
fn reduce(sight: Sight) -> Kept {
    match sight {
        Sight::Still(shot) => shrink(&shot),
        Sight::Wave(peaks) => Kept::Wave(peaks.into()),
        Sight::Bars(bars) => Kept::Bars(bars.into()),
    }
}

/// `shot` réduite à [`HEIGHT`] lignes au plus.
fn shrink(shot: &Shot) -> Kept {
    let (size, rgba) = reduced(shot, HEIGHT as usize);
    Kept::Still { size, rgba }
}

/// `shot` réduite à `height` lignes au plus, chaque pixel la moyenne du
/// bloc de la source qu'il couvre ; sa taille et ses pixels RVBA. L'affiche
/// d'un projet s'y réduit aussi (`poster.rs`).
pub(crate) fn reduced(shot: &Shot, height: usize) -> ([usize; 2], Vec<u8>) {
    let (width, tall) = (shot.width as usize, shot.height as usize);
    let rows = tall.min(height).max(1);
    let columns = (width * rows / tall.max(1)).max(1);
    let mut rgba = Vec::with_capacity(columns * rows * 4);
    for row in 0..rows {
        let (top, bottom) = (
            row * tall / rows,
            ((row + 1) * tall / rows).max(row * tall / rows + 1),
        );
        for column in 0..columns {
            let left = column * width / columns;
            let right = ((column + 1) * width / columns).max(left + 1);
            rgba.extend(average(shot, (left, right), (top, bottom)));
        }
    }
    ([columns, rows], rgba)
}

/// La moyenne des pixels de `shot` dans le bloc `columns` × `rows`.
fn average(shot: &Shot, columns: (usize, usize), rows: (usize, usize)) -> [u8; 4] {
    let width = shot.width as usize;
    let mut sum = [0_u32; 4];
    let mut count = 0_u32;
    for y in rows.0..rows.1 {
        let line = shot
            .rgba
            .get(y * width * 4..(y + 1) * width * 4)
            .unwrap_or(&[]);
        for pixel in line
            .as_chunks::<4>()
            .0
            .iter()
            .take(columns.1)
            .skip(columns.0)
        {
            for (total, channel) in sum.iter_mut().zip(pixel) {
                *total += u32::from(*channel);
            }
            count += 1;
        }
    }
    sum.map(|total| u8::try_from(total / count.max(1)).unwrap_or(u8::MAX))
}

/// Une image RVBA en PNG.
pub(crate) fn encode_png(size: [usize; 2], rgba: &[u8]) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let [width, height] = size.map(|side| u32::try_from(side).unwrap_or(u32::MAX));
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(io::Error::other)?;
    writer.write_image_data(rgba).map_err(io::Error::other)?;
    writer.finish().map_err(io::Error::other)?;
    Ok(bytes)
}

/// Un PNG RVBA que [`encode_png`] a écrit ; `None` pour toute autre forme.
fn decode_png(bytes: &[u8]) -> Option<Kept> {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info().ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut rgba).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    rgba.truncate(info.buffer_size());
    let size = [info.width as usize, info.height as usize];
    Some(Kept::Still { size, rgba })
}

/// Les pics qu'[`store`] a écrits : trois entiers de seize bits par seau.
fn decode_peaks(bytes: &[u8]) -> Option<Kept> {
    let (triples, rest) = bytes.as_chunks::<6>();
    if !rest.is_empty() || triples.is_empty() {
        return None;
    }
    let peaks = triples.iter().map(|[a, b, c, d, e, f]| Peak {
        min: i16::from_le_bytes([*a, *b]),
        max: i16::from_le_bytes([*c, *d]),
        rms: i16::from_le_bytes([*e, *f]),
    });
    Some(Kept::Wave(peaks.collect()))
}

/// Les temps forts qu'[`store`] a écrits : numérateur et dénominateur de
/// chacun, deux entiers de soixante-quatre bits.
fn decode_bars(bytes: &[u8]) -> Option<Kept> {
    let (pairs, rest) = bytes.as_chunks::<16>();
    if !rest.is_empty() {
        return None;
    }
    let bars = pairs.iter().map(|pair| {
        let (num, den) = pair.split_at(8);
        let num = i64::from_le_bytes(num.try_into().ok()?);
        let den = u32::try_from(i64::from_le_bytes(den.try_into().ok()?)).ok()?;
        Timecode::new(num, den).ok()
    });
    Some(Kept::Bars(bars.collect::<Option<Vec<_>>>()?.into()))
}

/// Le dossier d'un média : son fichier, sa durée et son identifiant, sans
/// rien qu'un système de fichiers refuse.
pub(super) fn folder(medium: &Medium) -> String {
    let name = medium.name.as_deref().unwrap_or("media");
    let duration = medium.duration;
    let raw = format!("{name}-{}_{}-{}", duration.num(), duration.den(), medium.id);
    raw.chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Les fichiers sous `root`, les plus anciennement écrits effacés tant
/// qu'ils pèsent plus que [`CAP`].
fn sweep(root: &Path) -> io::Result<()> {
    let mut files = Vec::new();
    for folder in fs::read_dir(root)?.flatten() {
        for file in fs::read_dir(folder.path())?.flatten() {
            let meta = file.metadata()?;
            let written = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            files.push((written, meta.len(), file.path()));
        }
    }
    files.sort();
    let mut total: u64 = files.iter().map(|(_, bytes, _)| bytes).sum();
    for (_, bytes, path) in files {
        if total <= CAP {
            break;
        }
        fs::remove_file(path)?;
        total = total.saturating_sub(bytes);
    }
    Ok(())
}
