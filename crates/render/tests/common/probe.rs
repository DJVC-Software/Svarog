//! Ce qu'on mesure d'un rendu : son compte de trames, sa durée, les
//! empreintes de ses trames une à une, et le `ssim` entre deux fichiers.
//!
//! Des sondes, jamais des assertions — sauf [`check_duration`], qui porte
//! un critère d'acceptation mot pour mot. Elles vivent ici plutôt que
//! dans le test qui les a fait naître (SV-081) parce que SV-082, qui rend
//! une seule trame, mesurera les mêmes choses.
//!
//! Toutes lisent le flux vidéo seul (`v:0`), sauf [`audio_duration`], que
//! SV-266 a fait naître pour comparer la longueur des deux flux ;
//! l'**origine** du son ne se voit pas ici — elle s'asserte sur le graphe
//! (`compile/tests/audio.rs`).

use std::error::Error as StdError;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, Prober};
use svarog_timeline::Timecode;

/// La sortie standard de `command`, ou son stderr en erreur.
fn output_of(mut command: Command, what: &str) -> Result<String, Box<dyn StdError>> {
    let probed = command.stdin(Stdio::null()).output()?;
    if !probed.status.success() {
        let stderr = String::from_utf8_lossy(&probed.stderr);
        return Err(format!("{what} : {} :\n{stderr}", probed.status).into());
    }
    Ok(String::from_utf8(probed.stdout)?)
}

/// Combien de trames vidéo `file` porte, comptées une à une.
///
/// À mesurer **avant** tout [`ssim`], qui ne se plaint jamais d'une
/// différence de longueur.
pub fn frame_count(binaries: &FfmpegBinaries, file: &Path) -> Result<usize, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffprobe());
    command.args(["-v", "error", "-select_streams", "v:0", "-count_frames"]);
    command.args(["-show_entries", "stream=nb_read_frames", "-of", "csv=p=0"]);
    command.arg(file);
    Ok(output_of(command, "compte de trames")?.trim().parse()?)
}

/// La durée du conteneur de `file`, celle que la sonde de `media` rend.
///
/// Exacte, et non à une trame près : c'est ce que SV-266 mesure du rendu
/// d'une timeline dont chaque borne tombe sur la trame.
pub fn container_duration(
    binaries: &FfmpegBinaries,
    file: &Path,
) -> Result<Timecode, Box<dyn StdError>> {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    Ok(prober.probe(file)?.duration)
}

/// La durée du flux **audio** de `file`, en secondes décimales : de quoi
/// comparer la longueur de l'image et celle du son, ce que SV-081 avait
/// mesuré à 120 ms d'écart sur une fixture hors trame.
pub fn audio_duration(
    binaries: &FfmpegBinaries,
    file: &Path,
) -> Result<Timecode, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffprobe());
    command.args(["-v", "error", "-select_streams", "a:0"]);
    command.args(["-show_entries", "stream=duration", "-of", "csv=p=0"]);
    command.arg(file);
    Ok(Timecode::from_decimal(
        output_of(command, "durée du son")?.trim(),
    )?)
}

/// La durée du flux vidéo de `file`, que `ffprobe` donne en secondes
/// décimales : la sonde de `media` ne rend que celle du conteneur.
///
/// **C'est la seule durée qui voie une image trop courte.** Le conteneur
/// vaut le `max` de ses flux et le son est exact depuis SV-266 : mesuré
/// sur six trous d'une trame, le conteneur lit 0,240000 s que l'image en
/// porte deux (0,080000) ou six (0,240000). Une assertion sur lui serait
/// verte des deux côtés du défaut de SV-283, et c'est pourquoi cette
/// sonde est publique.
pub fn video_duration(
    binaries: &FfmpegBinaries,
    file: &Path,
) -> Result<Timecode, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffprobe());
    command.args(["-v", "error", "-select_streams", "v:0"]);
    command.args(["-show_entries", "stream=duration", "-of", "csv=p=0"]);
    command.arg(file);
    Ok(Timecode::from_decimal(output_of(command, "durée")?.trim())?)
}

/// Le conteneur et le flux vidéo de `file` durent-ils `expected` à une
/// trame près ? C'est le critère de SV-081, mot pour mot.
///
/// La tolérance d'une trame n'est pas un arrondi de confort : la borne de
/// fin d'une fenêtre n'est pas contrainte, et elle ajoute au plus une
/// trame (`render/src/domain/range.rs`).
///
/// **La trame vaut ici `1/25 s` en dur**, la cadence de toutes les
/// timelines de `tests/`. À une autre cadence la tolérance serait fausse :
/// SV-082 devra faire entrer la `FrameRate` plutôt que de la deviner, un
/// `expected` en secondes ne la portant pas.
pub fn check_duration(
    binaries: &FfmpegBinaries,
    file: &Path,
    expected: Timecode,
) -> Result<(), Box<dyn StdError>> {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let frame = Timecode::new(1, 25)?;
    for (what, measured) in [
        ("conteneur", prober.probe(file)?.duration),
        ("flux vidéo", video_duration(binaries, file)?),
    ] {
        let delta = measured.checked_sub(expected)?;
        assert!(
            Timecode::new(-1, 25)? <= delta && delta <= frame,
            "{what} : durée {measured:?} s, attendu {expected:?} s à une trame près"
        );
    }
    Ok(())
}

/// Les empreintes des trames vidéo de `file`, dans l'ordre, `filters`
/// appliqués d'abord s'il y en a.
///
/// Seule l'empreinte est gardée, jamais la ligne entière : les `pts` de
/// deux rendus diffèrent par construction — le montage d'une fenêtre
/// repart de zéro.
pub fn frame_hashes(
    binaries: &FfmpegBinaries,
    file: &Path,
    filters: Option<&str>,
) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error"]);
    command.arg("-i").arg(file);
    command.args(["-map", "0:v"]);
    if let Some(filters) = filters {
        command.args(["-vf", filters]);
    }
    command.args(["-fflags", "+bitexact", "-f", "framemd5", "-"]);
    let listing = output_of(command, "empreintes par trame")?;
    Ok(listing
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .filter_map(|line| line.rsplit(',').next())
        .map(|hash| hash.trim().to_owned())
        .collect())
}

/// La couleur du pixel `at` de la trame `frame` de `file`, en RGB.
///
/// Trois octets bruts, jamais une image encodée : ce qui se lit est la
/// valeur, sans encodeur entre elle et l'assertion.
///
/// `format=rgb24` vient **avant** le `crop` : mesuré en le subissant,
/// `crop=1:1` sur un flux yuv420p échoue par « Invalid too big or non
/// positive size for width '0' », le sous-échantillonnage chroma
/// divisant la largeur par deux.
pub fn pixel(
    binaries: &FfmpegBinaries,
    file: &Path,
    frame: usize,
    at: (u32, u32),
) -> Result<[u8; 3], Box<dyn StdError>> {
    let (x, y) = at;
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error"]);
    command.arg("-i").arg(file);
    command.args([
        "-vf",
        &format!("select=eq(n\\,{frame}),format=rgb24,crop=1:1:{x}:{y}"),
    ]);
    // `-fps_mode`, non `-vsync` : celui-ci a été retiré en ffmpeg 9, qui
    // refuse la ligne de commande entière par « Unrecognized option ».
    command.args(["-frames:v", "1", "-fps_mode", "passthrough"]);
    command.args(["-f", "rawvideo", "-"]);
    let probed = command.stdin(Stdio::null()).output()?;
    if !probed.status.success() {
        let stderr = String::from_utf8_lossy(&probed.stderr);
        return Err(format!("pixel : {} :\n{stderr}", probed.status).into());
    }
    let [red, green, blue] = probed.stdout[..] else {
        return Err(format!("pixel : {} octets pour un RGB", probed.stdout.len()).into());
    };
    Ok([red, green, blue])
}

/// Le `SSIM All` entre la part de `whole` que `cut` découpe et tout
/// `part`, tel que le filtre `ssim` de ffmpeg le rapporte sur stderr.
///
/// `cut` est une chaîne de filtres, `trim=start=2:end=4` par exemple :
/// c'est par elle qu'un test choisit la fenêtre comparée, et donc qu'il
/// peut en demander une **fausse** pour étalonner la mesure.
///
/// Sans `stats_file` : le `:` d'un chemin Windows absolu y est lu comme
/// un séparateur d'options (« No option name near … »). Le résumé se lit
/// en `-v info -nostats`.
pub fn ssim(
    binaries: &FfmpegBinaries,
    whole: &Path,
    part: &Path,
    cut: &str,
) -> Result<f64, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "info", "-nostats"]);
    command.arg("-i").arg(whole);
    command.arg("-i").arg(part);
    command.args(["-filter_complex"]);
    command.arg(format!(
        "[0:v]{cut},setpts=PTS-STARTPTS[a];[1:v]setpts=PTS-STARTPTS[b];[a][b]ssim"
    ));
    command.args(["-f", "null", "-"]);
    let measured = command.stdin(Stdio::null()).output()?;
    let report = String::from_utf8_lossy(&measured.stderr).into_owned();
    if !measured.status.success() {
        return Err(format!("ssim : {} :\n{report}", measured.status).into());
    }
    let all = report
        .rsplit("All:")
        .next()
        .filter(|_| report.contains("All:"))
        .ok_or("ssim : aucun « All: » dans le rapport")?;
    let value = all
        .split_whitespace()
        .next()
        .ok_or("ssim : « All: » sans valeur")?;
    Ok(value.parse()?)
}
