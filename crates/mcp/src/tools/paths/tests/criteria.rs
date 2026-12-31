//! Les trois critères d'acceptation du ticket : `../../etc/passwd`, un lien
//! vers l'extérieur, un chemin UNC.

use super::*;

/// Le premier critère, **dans la forme que le ticket écrit** : une forme
/// relative littérale, `../../etc/passwd`.
///
/// Elle est refusée parce que la garde n'admet qu'un chemin absolu, et le
/// test le montre là où c'est dur : le répertoire courant du processus est
/// déclaré racine. Une garde qui joindrait la forme relative à ce
/// répertoire, ou à la première racine, ferait tomber ce test seulement
/// si la cible sort ; celle qui joindrait sans sortir passerait. La
/// seconde moitié ferme cela : `neuf.svarog`, qui *tomberait* sous la
/// racine si la jonction avait lieu, est refusé aussi.
#[test]
fn the_parent_traversal_the_ticket_writes_is_refused() -> TestResult {
    let courant = std::env::current_dir()?;
    let roots = Roots::declare(std::slice::from_ref(&courant))?;
    for written in ["../../etc/passwd", "neuf.svarog", ""] {
        let refused = checked(&ToolPath(written.to_owned()), &roots, "path")
            .err()
            .ok_or_else(|| format!("forme relative acceptée : « {written} »"))?;
        assert_eq!(refused.code, "path_outside_roots", "« {written} »");
    }
    Ok(())
}

/// Le même critère sous sa forme absolue, celle qu'un agent écrit après
/// avoir lu la description publiée. Les deux cibles comptent : celle qui
/// ne désigne rien (`etc/passwd`) et celle qui désigne un fichier qui
/// **existe** hors racine — sans la seconde, le refus pourrait venir de
/// l'inexistence et non de la borne.
#[test]
fn an_absolute_parent_traversal_out_of_the_roots_is_refused() -> TestResult {
    let ground = Ground::new()?;
    let passwd = ground
        .racine
        .join("..")
        .join("..")
        .join("etc")
        .join("passwd");
    let réel = ground.racine.join("..").join("dehors").join("réel.txt");
    // L'oracle : le fichier visé existe bel et bien.
    assert!(ground.dehors.join("réel.txt").is_file());
    for chemin in [&passwd, &réel] {
        let refused = ground.refusal(chemin)?;
        assert_eq!(refused.code, "path_outside_roots", "{}", chemin.display());
    }
    Ok(())
}

/// Le deuxième critère du ticket : un lien qui sort est suivi, pas nettoyé.
///
/// Une normalisation purement lexicale laisserait le chemin sous la racine
/// et l'accepterait ; c'est `fs::canonicalize` qui résout le point
/// d'analyse, et c'est ce que ce test garde — il est le seul dont le
/// verdict en dépende.
///
/// Le test dit **ce qu'il a prouvé** : la nature du point d'analyse posé
/// est affirmée contre ce que le système en rapporte, et le message
/// d'échec la nomme. Sur ce poste c'est une jonction ; ailleurs, un vrai
/// lien symbolique.
#[test]
fn a_link_that_leaves_the_roots_is_refused() -> TestResult {
    let ground = Ground::new()?;
    let lien = ground.racine.join("ailleurs");
    let posé = link_to(&ground.dehors, &lien)?;
    // L'oracle : le lien mène bien dehors, et le fichier s'y lit.
    assert_eq!(fs::read_to_string(lien.join("réel.txt"))?, "réel");
    // Et ce qui a été posé est bien un point d'analyse, pas une copie.
    let kind = fs::symlink_metadata(&lien)?.file_type();
    assert!(
        kind.is_symlink(),
        "point d'analyse attendu, {posé:?} annoncé, {kind:?} obtenu"
    );
    let refused = ground.refusal(&lien.join("réel.txt"))?;
    assert_eq!(refused.code, "path_outside_roots");
    // Et une écriture à venir sous le lien, que rien ne pourrait rattraper.
    let refused = ground.refusal(&lien.join("neuf.mp4"))?;
    assert_eq!(refused.code, "path_outside_roots");
    Ok(())
}

/// Un lien symbolique **pendant** : la cible n'existe pas encore.
///
/// La forme que Linux et macOS posent, et que Windows pose dès que le
/// privilège du lien symbolique est accordé — c'est le cas du runner de
/// la CI publique (SV-517). Sans ce privilège, sous Windows, le test le
/// dit et tombe : il n'a rien éprouvé.
#[test]
fn a_dangling_symlink_under_a_root_is_refused_and_nothing_is_written_through_it() -> TestResult {
    let ground = Ground::new()?;
    let (pendante, cible) = dangling(&ground);
    symlink_to(&cible, &pendante).map_err(|error| {
        format!(
            "condition de poste, non défaut de la garde : lien symbolique non créé ({error}). \
             Le cas « lien symbolique pendant » n'est pas éprouvé."
        )
    })?;
    refused_through(&ground, &pendante, &cible)
}

/// Une jonction NTFS **pendante**, que Windows crée sans privilège
/// (`mklink /J`) : la forme qu'un poste sans mode développeur pose.
#[cfg(windows)]
#[test]
fn a_dangling_junction_under_a_root_is_refused_and_nothing_is_written_through_it() -> TestResult {
    let ground = Ground::new()?;
    let (pendante, cible) = dangling(&ground);
    junction_to(&cible, &pendante)?;
    refused_through(&ground, &pendante, &cible)
}

/// Le lien à poser sous la racine, et sa cible, absente, hors d'elle.
fn dangling(ground: &Ground) -> (PathBuf, PathBuf) {
    (
        ground.racine.join("pendante"),
        ground.dehors.join("pas-encore"),
    )
}

/// Le lien `pendante` vers `cible`, absente, refusé, puis refusé encore
/// une fois la cible née, sans que rien ne s'y écrive.
///
/// C'est le cas que la remontée d'ancêtres confondait avec un nom neuf :
/// mesuré, `fs::canonicalize` d'une jonction pendante rend `os error 2`,
/// exactement comme un nom qui n'existe pas, et un lien symbolique pendant
/// rend `NotFound` sous Unix. Empiler son nom rendait un chemin sous la
/// racine, et l'écriture partait dehors dès la cible créée — mesuré
/// aussi. La garde demande donc `fs::symlink_metadata` avant d'empiler.
fn refused_through(ground: &Ground, pendante: &Path, cible: &Path) -> TestResult {
    // L'oracle : le point d'analyse existe, et ne se résout pas.
    assert!(fs::symlink_metadata(pendante)?.file_type().is_symlink());
    assert!(fs::canonicalize(pendante).is_err());

    let sortie = pendante.join("sortie.mp4");
    assert_eq!(ground.refusal(&sortie)?.code, "path_outside_roots");
    assert_eq!(ground.refusal(pendante)?.code, "path_outside_roots");

    // La cible naît : l'écriture serait partie dehors si la garde avait
    // accepté.
    fs::create_dir_all(cible)?;
    assert!(fs::canonicalize(pendante).is_ok());
    assert_eq!(ground.refusal(&sortie)?.code, "path_outside_roots");
    assert!(!cible.join("sortie.mp4").exists());
    Ok(())
}

/// Le troisième critère, moitié « refusé » : elle ne dépend d'aucun
/// service du poste.
///
/// Un hôte qui n'existe pas épuise la remontée d'ancêtres jusqu'à `None`,
/// et un partage administratif qui répond ne tombe sous aucune racine
/// locale — `VerbatimUNC` n'est pas `VerbatimDisk`, et la comparaison
/// inclut le composant de préfixe.
#[test]
fn a_unc_path_outside_the_roots_is_refused() -> TestResult {
    let ground = Ground::new()?;
    let inconnu = Path::new(r"\\svarog-aucun-hote\part\x.mp4");
    assert_eq!(ground.refusal(inconnu)?.code, "path_outside_roots");
    Ok(())
}

/// Le troisième critère, moitié « accepté ». **Elle dépend du poste** : le
/// partage administratif local doit répondre.
///
/// Le ticket demande que les chemins UNC soient *gérés*, pas refusés en
/// bloc, et le refus seul ne distingue pas les deux : mesuré, une garde
/// qui rejette tout préfixe autre qu'un disque laisse la moitié « refusé »
/// verte. C'est cette moitié-ci qui la fait tomber — et c'est pour cela
/// qu'elle ne se saute pas.
#[cfg(windows)]
#[test]
fn a_unc_path_under_a_declared_root_is_accepted() -> TestResult {
    let partage = Path::new(r"\\localhost\C$\Windows");
    assert!(
        fs::canonicalize(partage).is_ok(),
        "condition de poste, non défaut de la garde : le partage administratif \
         local ne répond pas (service SMB, compte sans partage administratif, \
         ou filtrage de jeton UAC distant). Le cas UNC « accepté » n'est pas éprouvé."
    );
    let roots = Roots::declare(&[partage.to_path_buf()])?;
    let sous = partage.join("neuf.mp4");
    let accepted = checked(
        &ToolPath(sous.to_string_lossy().into_owned()),
        &roots,
        "path",
    )?;
    assert_eq!(accepted.as_path(), sous);
    Ok(())
}
