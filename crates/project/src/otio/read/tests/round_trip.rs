//! L'aller-retour : un montage exporté, relu, et ce qui en revient — les
//! quatre critères de SV-117 qui portent sur les fixtures.
//!
//! **La seule égalité d'octets que le format autorise est celle du
//! ré-export**, et c'est le critère : `to_otio` du projet relu, caractère
//! pour caractère, contre l'export de départ. Ni l'égalité de timeline
//! (obstacle 1 : `to_otio` n'est pas injective, quatre couples d'états
//! distincts rendent le même texte), ni celle de
//! `serde_json::to_value(&timeline)` (obstacle 2 : la base d'un `Timecode`
//! ne traverse le format que dans un sens, et `base.rs` le montre).
//!
//! Ce qui se compare donc : `tracks()`, `markers()` et `regions()` au
//! `PartialEq` du domaine, `dropped` vide, et le texte du ré-export.
//!
//! Deux montages, et le second est indispensable : `fixtures::multitrack()`
//! n'exerce ni trou, ni transition, ni vitesse, ni marqueur, ni un seul appel
//! au port des médias (obstacle 3, 52 chemins de champs morts). `montage.rs`
//! monte ce qu'elle laisse mort, `rich.rs` en tient l'aller-retour et
//! `media.rs` éprouve le port sur l'URL qu'il écrit ; ici ne vit que
//! l'aller-retour de la fixture nommée par le critère, et les trois outils que
//! les autres fichiers partagent.

use svarog_timeline::{Timeline, fixtures};

use super::*;
use crate::otio::to_otio;

mod base;
mod media;
mod montage;
mod rich;

/// Le projet « Référence » sur `timeline`, daté de l'instant de l'import.
///
/// Les deux dates et la version du logiciel viennent de l'appelant des deux
/// côtés de l'aller-retour : le format n'en porte aucune (`otio.rs`), et un
/// projet relu les tient de [`OtioDeps`]. Les faire coïncider ici est ce qui
/// rend le ré-export comparable au départ sans rien masquer — l'export
/// n'écrit ni date ni version.
fn project(timeline: Timeline) -> Project {
    let metadata = ProjectMeta {
        name: "Référence".to_owned(),
        created_at: IMPORTED_AT,
        modified_at: IMPORTED_AT,
        app_version: APP_VERSION.to_owned(),
    };
    Project::new(metadata, timeline)
}

/// L'export de `project`, dans le répertoire d'où l'import le relit : les
/// chemins de médias y sont relatifs, et les deux faces doivent donc lire le
/// même répertoire.
fn exported(project: &Project) -> Result<String, Error> {
    to_otio(project, &otio_dir())
}

/// Le projet que `text` donne, `resolver` tenant l'index des médias.
fn back(text: &str, resolver: &mut Resolutions) -> Result<ImportReport, Error> {
    let dir = otio_dir();
    from_otio(
        text,
        OtioDeps {
            otio_dir: &dir,
            bounds: &Anywhere,
            media: resolver,
            defaults: None,
            imported_at: IMPORTED_AT,
            app_version: APP_VERSION,
        },
    )
}

/// Critère 1 : l'aller-retour de `fixtures::multitrack()` rend le même
/// montage, ne perd rien, et se ré-exporte au caractère près.
///
/// Les trois dernières assertions sont des repères recopiés à la main, et
/// elles disent ce que l'épreuve **ne** couvre pas : la fixture n'a ni
/// marqueur ni région, donc ces deux égalités-là sont vides des deux côtés et
/// ne peuvent rien attraper. C'est `rich.rs` qui les éprouve.
///
/// Tombe sur : une piste perdue, un verrou ou un nom de piste perdu, un
/// identifiant de clip régénéré, un calque posé ailleurs, un import qui rend
/// une timeline vide.
#[test]
fn the_multitrack_round_trip_gives_back_the_same_tracks_markers_and_regions() -> TestResult {
    let source = project(fixtures::multitrack()?);
    let text = exported(&source)?;
    let mut resolver = Resolutions::default();
    let report = back(&text, &mut resolver)?;
    let after = &report.project.timeline;
    assert_eq!(after.tracks(), source.timeline.tracks());
    assert_eq!(after.markers(), source.timeline.markers());
    assert_eq!(after.regions(), source.timeline.regions());
    assert_eq!(report.dropped, Vec::new());
    assert_eq!(exported(&report.project)?, text);
    assert_eq!(after.tracks().len(), 3);
    assert_eq!(after.markers().iter().count(), 0);
    assert_eq!(after.regions().iter().count(), 0);
    Ok(())
}

/// Le même aller-retour ne demande **rien** au port : la fixture n'a aucun
/// média, et son export n'écrit donc pas une URL.
///
/// Les deux derniers repères sont relevés sur le texte de l'export, non sur ce
/// que l'import en a fait : ils disent pourquoi le port ne doit pas être
/// appelé, et ils tomberaient si l'export venait à nommer un fichier là où
/// l'index du montage est vide.
///
/// Tombe sur : un import qui sonde « au cas où », un import qui écrit dans
/// l'index du projet — l'index appartient à qui tient le port.
#[test]
fn the_multitrack_round_trip_asks_the_resolver_nothing() -> TestResult {
    let source = project(fixtures::multitrack()?);
    let text = exported(&source)?;
    let mut resolver = Resolutions::default();
    let report = back(&text, &mut resolver)?;
    assert_eq!(resolver.calls(), Vec::<PathBuf>::new());
    assert_eq!(report.project.media, MediaIndex::default());
    assert_eq!(text.matches("target_url").count(), 0);
    assert_eq!(text.matches("MissingReference.1").count(), 3);
    assert_eq!(text.matches("GeneratorReference.1").count(), 2);
    Ok(())
}
