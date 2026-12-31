//! Ce qu'un projet écrit **avant** SV-266 rend encore, mesuré.
//!
//! Le ticket a délibérément laissé la relecture permissive : refuser à
//! l'ouverture transformerait un défaut en perte de travail, et
//! `Project::from_json` accepte donc une borne hors trame
//! (`timeline/frames.rs`, `project/tests/io.rs`). La contrepartie est que
//! **le rendu d'un tel projet garde le défaut** : `compile/pin.rs` rend
//! `None` pour toute pièce sans compte entier de trames, la branche reste
//! celle d'avant le ticket, et le graphe est mot pour mot celui que SV-081
//! mesurait.
//!
//! Mesuré sur ffmpeg 9.0.1, géométrie du ticket — quatre trous de 0,017 s,
//! quatre morceaux de 0,483 s, trou d'abord, débuts de source 0/1/2/3, le
//! tout pour **2 s exactement** : **56 trames, 2,240000 s de conteneur**,
//! quand le son en reçoit 2,000000, soit **240 ms** d'écart.
//!
//! **Ce rendu s'est éloigné des 50 trames occupées avec SV-283, et c'est
//! assumé.** Il en rendait 53 pour 2,120000 s, soit 120 ms d'écart :
//! deux défauts s'y masquaient. Chacun des quatre trous de 0,017 s vaut
//! déjà une trame pleine — `color=d=` rend `ceil(D · R)` —, et l'avance
//! manquante de `concat` (SV-283) en jetait une partie par hasard. Le
//! dépôt ne garde pas un défaut parce qu'il en annule un autre ; ce qui
//! reste ici est le premier, entier.
//!
//! **Il est porté par SV-286**, qui cale ces bornes au rendu ou à la
//! relecture ; son critère est que cette géométrie rende 50 trames et
//! 2,000000 s d'image. Un rendu de chemin utilisateur réel — rouvrir un
//! projet antérieur à SV-266 — ne s'aggrave pas sans qu'un ticket en
//! programme la fermeture.
//!
//! Ce que l'utilisateur en apprend, aujourd'hui : `Timeline::validate` et
//! `project_open` nomment chaque borne ; `svarog render` ne dit rien,
//! `RenderJob::new` jetant `loaded.violations` par conception — c'est
//! `svarog project validate` (**SV-173**, pas encore livré) qui doit les
//! nommer en CLI. L'écart est consigné au backlog.
//!
//! La géométrie s'écrit ici en JSON parce que c'est la seule porte qui
//! reste : les huit opérations du domaine la refusent toutes, et c'est le
//! ticket. C'est aussi, à la lettre, ce qu'un `.svarog` de schéma 1
//! contient.

use std::fs;

use svarog_timeline::{MediaId, Timecode, Timeline};

use super::common;
use super::{TestResult, imported, rendered};

/// Le trou de la géométrie du ticket, en millièmes de seconde.
const GAP: i64 = 17;

/// Le morceau de la géométrie du ticket, en millièmes de seconde.
const PIECE: i64 = 483;

/// Ce que cette géométrie rend, et ce qu'elle devrait rendre : 56 trames
/// et 2,240000 s pour les 50 trames et 2 s qu'elle occupe. **53 et
/// 2,120000 s avant SV-283** — voir l'en-tête du module.
const RENDERED: usize = 56;

/// La timeline de la géométrie hors trame, écrite comme un fichier de
/// schéma 1 l'écrit, et relue **avec** les règles du domaine — qui
/// l'acceptent, la trame n'étant pas un invariant d'état.
fn forged(media: MediaId) -> Result<Timeline, Box<dyn std::error::Error>> {
    let media = serde_json::to_string(&media)?;
    let mut clips = Vec::with_capacity(4);
    for rank in 0..4 {
        let position = (GAP + PIECE) * rank + GAP;
        clips.push(format!(
            concat!(
                r#"{{ "id": {id}, "media": {media}, "#,
                r#""source": {{ "start": "{rank}/1", "duration": "{piece}/1000" }}, "#,
                r#""position": "{position}/1000", "speed": "1/1", "enabled": true }}"#
            ),
            id = rank + 1,
            media = media,
            rank = rank,
            piece = PIECE,
            position = position,
        ));
    }
    let json = format!(
        concat!(
            r#"{{ "settings": {{ "time_base": 48000, "frame_rate": "25/1", "#,
            r#""resolution": [640, 360] }}, "tracks": [{{ "id": 0, "kind": "Video", "#,
            r#""name": "V1", "muted": false, "locked": false, "clips": [{clips}], "#,
            r#""transitions": {{}}, "layers": [] }}], "markers": [], "regions": [], "#,
            r#""links": [], "ids": {{ "next": 100 }} }}"#
        ),
        clips = clips.join(","),
    );
    Ok(serde_json::from_str(&json)?)
}

/// La mesure d'avant SV-266, rejouée sur le code livré : le défaut est
/// **toujours là** pour un projet ancien, et il n'est fermé qu'à la pose.
///
/// Ce test tombe le jour où **SV-286** calera ces bornes à la lecture ou
/// au rendu ; il porte alors la mesure qui l'aura motivé. Il garde aussi
/// le nœud de `compile/concat.rs` **dans l'autre sens** : sans lui ce
/// rendu retombe à 53 trames, non par justesse mais parce qu'un second
/// défaut en rognait le premier.
#[test]
fn a_project_written_before_the_rule_still_renders_fifty_six_frames() -> TestResult {
    let Some(binaries) = common::ffmpeg("projet antérieur à la règle")? else {
        return Ok(());
    };
    let dir = common::temp_dir("frames-legacy")?;
    let (index, media) = imported(&binaries, &dir, "25")?;
    let timeline = forged(media)?;
    assert_eq!(
        timeline.duration(),
        Timecode::new(2, 1)?,
        "la géométrie du ticket occupe deux secondes exactement"
    );
    let measured = rendered(&binaries, &timeline, &index, (&dir, "ancien"))?;
    assert_eq!(measured.frames, RENDERED, "50 trames occupées, 56 rendues");
    assert_eq!(measured.container, Timecode::new(56, 25)?, "2,240000 s");
    assert_eq!(measured.audio, Timecode::new(2, 1)?, "le son, exact");
    // L'écart, et non une seconde égalité littérale sur l'image : écrire
    // les deux ferait découler celle-ci de celles-là, et elle ne pourrait
    // plus tomber seule. C'est la seule ligne qui lise le flux vidéo.
    assert_eq!(
        measured.video.checked_sub(measured.audio)?,
        Timecode::new(6, 25)?,
        "240 ms d'écart entre l'image et le son"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Et le domaine le **nomme**, lui : chaque borne hors trame est un
/// constat de `validate`, la cadence comprise. C'est tout ce qu'un
/// utilisateur a aujourd'hui, et c'est `project_open` qui le lui donne —
/// `svarog render` n'en dit rien (SV-173).
#[test]
fn the_same_project_has_every_bound_named_by_validate() -> TestResult {
    let Some(binaries) = common::ffmpeg("projet antérieur, constats")? else {
        return Ok(());
    };
    let dir = common::temp_dir("frames-legacy-named")?;
    let (_, media) = imported(&binaries, &dir, "25")?;
    let mut timeline = forged(media)?;
    let named: Vec<String> = timeline
        .validate()
        .iter()
        .map(ToString::to_string)
        .collect();
    // Quatre positions et quatre fins, dont deux — 1 s et 2 s — tombent
    // par hasard sur la trame : six constats, et non huit. C'est
    // précisément ce que « les arrondis s'accumulent » veut dire, une
    // borne juste ne rachetant pas celles d'avant.
    assert_eq!(named.len(), 6, "{named:?}");
    assert_eq!(
        named[0],
        "piste TrackId(0) : 17/1000 s hors trame : trame précédente 0/1 s à 25/1 i/s"
    );
    assert_eq!(timeline.repair()?, [], "la réparation ne cale rien");
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
