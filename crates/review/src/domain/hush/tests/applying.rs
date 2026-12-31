//! « Appliquer » : un `extract` par coupe, de la dernière à la première,
//! en un lot gardé par la voix et son groupe.

use super::*;
use crate::domain::edit::tests::{link, lock, plan3, voice};
use crate::domain::{Edit, MOST_CUTS, Op};

/// La mutation qu'il tue : des coupes jouées du début vers la fin, dont
/// la première avancerait les suivantes sous leur intervalle.
#[test]
fn the_cuts_go_from_the_last_to_the_first_in_one_batch() -> TestResult {
    let scene = scene(|_| {})?;
    let (first, second) = (span((2, 1), (3, 1))?, span((5, 1), (6, 1))?);
    let edit = Edit::hush(&scene, &clip("9"), &[first, second]).ok_or("aucun lot")?;
    let expected = Op::Batch(vec![
        Op::Extract { range: second },
        Op::Extract { range: first },
    ]);
    assert_eq!(edit.op, expected);
    assert_eq!(edit.guard, vec![voice()?]);
    Ok(())
}

#[test]
fn a_single_cut_goes_alone() -> TestResult {
    let scene = scene(|_| {})?;
    let cut = span((2, 1), (3, 1))?;
    let edit = Edit::hush(&scene, &clip("9"), &[cut]).ok_or("aucune coupe")?;
    assert_eq!(edit.op, Op::Extract { range: cut });
    Ok(())
}

/// Plan3 lié à la voix : la garde porte les deux, pour qu'un membre
/// déplacé depuis la proposition arrête l'écriture.
#[test]
fn the_batch_is_guarded_by_the_voice_and_its_members() -> TestResult {
    let scene = scene(|reply| link(reply, &[2, 3]))?;
    let cut = span((2, 1), (3, 1))?;
    let edit = Edit::hush(&scene, &clip("9"), &[cut]).ok_or("aucune coupe")?;
    assert_eq!(edit.guard, vec![voice()?, plan3()?]);
    Ok(())
}

/// `extract` laisse en place une piste verrouillée : un membre de la voix
/// qui y est posé se décalerait d'elle.
#[test]
fn a_voice_whose_member_is_locked_is_not_cut() -> TestResult {
    let scene = scene(|reply| {
        link(reply, &[2, 3]);
        lock(reply, 0);
    })?;
    let cut = span((2, 1), (3, 1))?;
    assert_eq!(Edit::hush(&scene, &clip("9"), &[cut]), None);
    Ok(())
}

#[test]
fn no_cut_or_more_than_a_batch_holds_writes_nothing() -> TestResult {
    let scene = scene(|_| {})?;
    assert_eq!(Edit::hush(&scene, &clip("9"), &[]), None);
    let many: Vec<TimeRange> = (0..=MOST_CUTS)
        .map(|frame| span((i64::try_from(frame)?, 24), (i64::try_from(frame)? + 1, 24)))
        .collect::<Result<_, _>>()?;
    assert_eq!(Edit::hush(&scene, &clip("9"), &many), None);
    Ok(())
}
