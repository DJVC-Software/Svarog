//! L'attache d'un projet neuf choisi sur l'accueil (SV-355) : sa création,
//! entre `tools/list` et la lecture, et ce qu'une reprise en refait.

use super::*;

/// Le projet neuf du critère : 9:16, à 30 images par seconde.
fn draft() -> Draft {
    Draft {
        name: "Essai".to_owned(),
        format: Format::Portrait,
        cadence: Cadence::Fps30,
    }
}

/// `unwritable`, ce que `project_new` rend quand le verrou ne s'écrit pas.
fn unwritable() -> Refusal {
    Refusal {
        code: "unwritable".to_owned(),
        message: "écriture impossible".to_owned(),
    }
}

/// Une fenêtre dont la création est en vol.
fn creating() -> Result<Review, Box<dyn StdError>> {
    let mut review = Review::creating(draft());
    review.deliver(Delivery::Ready)?;
    review.deliver(Delivery::Listed(Listing::default()))?;
    Ok(review)
}

/// Les mutations qu'il tue : la création sautée, la lecture partant
/// aussitôt après `tools/list` sur un fichier qui n'existe pas ; le
/// constat « ouverture » pendant la création.
#[test]
fn a_new_project_is_created_after_the_tools_then_read() -> TestResult {
    let mut review = Review::creating(draft());
    assert_eq!(review.deliver(Delivery::Ready)?, Some(Call::ListTools));
    let listed = Delivery::Listed(Listing::default());
    assert_eq!(review.deliver(listed)?, Some(Call::Create(draft())));
    assert_eq!(review.phase().label(), Some("création"));
    assert_eq!(review.deliver(Delivery::Created)?, Some(Call::Read));
    assert_eq!(review.deliver(read(None)?)?, None);
    assert_eq!(review.phase(), &Phase::Attached(Desk::new(scene()?)));
    Ok(())
}

/// Une création refusée n'a rien écrit : son refus se montre tel que le
/// serveur l'écrit, et « Relire » la refait.
///
/// La mutation qu'il tue : la reprise par la lecture, qui ne trouverait
/// aucun fichier.
#[test]
fn relire_after_a_refused_creation_creates_again() -> TestResult {
    let mut review = creating()?;
    assert_eq!(review.deliver(Delivery::Refused(unwritable()))?, None);
    assert_eq!(review.phase(), &Phase::Refused(unwritable()));
    assert_eq!(review.reread(), Some(Call::Create(draft())));
    Ok(())
}

/// Un fichier que la création a trouvé à sa place n'est jamais recréé :
/// la fenêtre dit « fichier existant », et « Relire » le lit.
///
/// La mutation qu'il tue : le projet neuf gardé après le fichier trouvé,
/// que « Relire » recréerait par-dessus.
#[test]
fn relire_after_a_file_found_in_place_reads_it_without_creating() -> TestResult {
    let mut review = creating()?;
    assert_eq!(review.deliver(Delivery::Exists)?, None);
    assert_eq!(review.phase().label(), Some("fichier existant"));
    assert_eq!(review.reread(), Some(Call::Read));
    Ok(())
}

/// Un projet créé ne l'est pas deux fois : la reprise d'une lecture
/// refusée après la création relit le fichier écrit.
///
/// La mutation qu'il tue : le projet neuf gardé après sa création, que la
/// reprise réécrirait.
#[test]
fn relire_after_the_creation_reads_without_creating_again() -> TestResult {
    let mut review = creating()?;
    review.deliver(Delivery::Created)?;
    review.deliver(Delivery::Refused(locked()))?;
    assert_eq!(review.reread(), Some(Call::Read));
    Ok(())
}
