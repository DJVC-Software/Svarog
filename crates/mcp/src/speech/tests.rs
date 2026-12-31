//! Le moteur de synthèse du serveur : construit au premier besoin, une
//! fois, partagé par les clones du serveur, son échec retenu. Les trois
//! refus du câblage, tels que l'agent les lit, sont dans `refusals.rs`.

use std::sync::Barrier;
use std::sync::atomic::Ordering;
use std::thread;

use super::*;
use crate::testing::{self, FakeSynthesizer, TestResult, Workspace};

mod refusals;

fn fake(workspace: &Workspace) -> Result<Arc<FakeSynthesizer>, Box<dyn std::error::Error>> {
    FakeSynthesizer::new(testing::synth_dir(workspace.path()))
}

fn offline() -> SynthesizerUnavailable {
    SynthesizerUnavailable::Offline {
        provider: Provider::ElevenLabs,
        variable: "SVAROG_OFFLINE",
    }
}

/// Construire le serveur, et lui demander le moteur qu'il porte, ne fait
/// pas tourner la fabrique : c'est toute la décision du câblage.
#[test]
fn the_server_builds_no_synthesizer_until_one_is_asked_for() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let (engine, builds) = testing::speaking(&fake);
    let server = testing::server_speaking(workspace.path(), engine)?;
    assert_eq!(
        server.speech().provider(),
        &Provider::Other("faux".to_owned())
    );
    assert_eq!(builds.load(Ordering::SeqCst), 0);
    server.speech().synthesizer()?;
    assert_eq!(builds.load(Ordering::SeqCst), 1);
    Ok(())
}

/// Le serveur se clone ; ses clones lisent la même cellule. Un moteur
/// gardé par valeur se construirait une fois par clone.
#[test]
fn every_clone_of_the_server_shares_one_synthesizer() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let (engine, builds) = testing::speaking(&fake);
    let server = testing::server_speaking(workspace.path(), engine)?;
    let clone = server.clone();
    let first = server.speech().synthesizer()?;
    let second = clone.speech().synthesizer()?;
    let third = server.speech().synthesizer()?;
    assert_eq!(builds.load(Ordering::SeqCst), 1);
    assert!(Arc::ptr_eq(&first, &second));
    assert!(Arc::ptr_eq(&first, &third));
    Ok(())
}

/// Deux premiers appels concurrents : une seule passe de la fabrique.
#[test]
fn two_first_calls_on_two_threads_build_once() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let (engine, builds) = testing::speaking(&fake);
    let start = Barrier::new(2);
    thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                start.wait();
                engine.synthesizer().map(drop)
            });
        }
    });
    assert_eq!(builds.load(Ordering::SeqCst), 1);
    Ok(())
}

/// Un échec ne se rejoue pas : sa cause est fixée pour la vie du
/// processus, et chaque appel rend le même refus.
#[test]
fn a_failed_build_is_remembered_and_never_retried() {
    let (engine, builds) = testing::refusing(Provider::ElevenLabs, offline());
    let first = engine.synthesizer().err();
    let second = engine.synthesizer().err();
    assert_eq!(builds.load(Ordering::SeqCst), 1);
    assert_eq!(first, Some(offline()));
    assert_eq!(second, first);
}
