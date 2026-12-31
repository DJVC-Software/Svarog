//! Un répertoire de travail naît neuf : un nom qu'une passe morte a laissé,
//! ou dont le cache traîne encore, est sauté.

use super::*;
use crate::testing::TestResult;

#[test]
fn a_name_left_by_a_dead_run_is_skipped_for_a_fresh_one() -> TestResult {
    let base = Workspace::new()?;
    let stale = base.path().join("reste");
    fs::create_dir_all(stale.join("voix"))?;
    fs::write(stale.join("voix").join("phrase.wav"), b"payee")?;
    let cached = base.path().join("cache-reste");
    fs::create_dir_all(cache_beside(&cached))?;
    let unused = base.path().join("neuf");

    let chosen = fresh([stale.clone(), cached.clone(), unused.clone()])?;

    assert_eq!(chosen, unused);
    assert_eq!(fs::read_dir(&chosen)?.count(), 0);
    assert!(
        stale.join("voix").join("phrase.wav").is_file(),
        "reste touché"
    );
    assert!(!cached.exists(), "un nom dont le cache traîne a été pris");
    Ok(())
}

#[test]
fn when_every_name_is_taken_none_is_handed_out() -> TestResult {
    let base = Workspace::new()?;
    let stale = base.path().join("reste");
    fs::create_dir_all(&stale)?;

    let chosen = fresh([stale]);

    assert_eq!(
        chosen.map_err(|error| error.kind()).err(),
        Some(io::ErrorKind::AlreadyExists)
    );
    Ok(())
}
