//! Les formes qu'un chemin prend, et ce que la garde en fait : ce qui
//! passe, ce qui ne passe pas, et ce que le service reçoit.

use super::*;

/// Un chemin sous une racine passe : c'est tout ce que la borne autorise, et
/// elle doit l'autoriser.
#[test]
fn a_path_under_a_root_is_accepted() -> TestResult {
    let ground = Ground::new()?;
    let dedans = ground.racine.join("dedans.txt");
    assert_eq!(ground.judge(&dedans)?.as_path(), dedans);
    Ok(())
}

/// Le piège central : `project_new` et `render_start` écrivent ce qui
/// n'existe pas encore. Canonicaliser le chemin entier les refuserait tous
/// les deux.
#[test]
fn a_file_that_does_not_exist_yet_is_accepted_under_a_root() -> TestResult {
    let ground = Ground::new()?;
    // Le parent est là.
    let neuf = ground.racine.join("neuf.svarog");
    assert!(!neuf.exists());
    assert_eq!(ground.judge(&neuf)?.as_path(), neuf);
    // Et deux niveaux de parents qui n'existent pas non plus.
    let profond = ground.racine.join("a").join("b").join("neuf.mp4");
    assert_eq!(ground.judge(&profond)?.as_path(), profond);
    Ok(())
}

/// Le service reçoit la forme que l'agent a écrite, jamais la forme
/// canonique : celle-ci est verbatim, et elle finirait recopiée dans le
/// fichier de projet, où plus aucun chemin de média ne se rendrait relatif.
#[test]
fn the_checked_path_keeps_the_form_the_agent_wrote() -> TestResult {
    let ground = Ground::new()?;
    let détour = ground.racine.join("sous").join("..").join("dedans.txt");
    let checked = ground.judge(&détour)?;
    assert_eq!(checked.as_path(), détour);
    assert!(!checked.as_path().to_string_lossy().contains(r"\\?\"));
    Ok(())
}

/// La racine elle-même n'est pas un chemin de fichier, et son frère n'est
/// pas sous elle : `project_new` sur l'une écrirait son verrou sur l'autre.
#[test]
fn neither_a_root_nor_its_sibling_is_a_valid_tool_path() -> TestResult {
    let ground = Ground::new()?;
    assert_eq!(ground.refusal(&ground.racine)?.code, "path_outside_roots");
    let mut voisin = ground.racine.clone().into_os_string();
    voisin.push(".lock");
    assert_eq!(
        ground.refusal(Path::new(&voisin))?.code,
        "path_outside_roots"
    );
    Ok(())
}

/// Une forme relative au lecteur n'est pas absolue : `canonicalize` la
/// résoudrait contre le répertoire courant caché de ce lecteur, que rien
/// dans le serveur ne pose.
///
/// **La racine déclarée est le répertoire courant, et c'est tout le test.**
/// Contre une racine quelconque, le refus tomberait pour la mauvaise
/// raison ; en déclarant ce répertoire-là, la résolution cachée
/// **passerait** la borne, et le test ne peut plus être vert que si la
/// forme est refusée pour ce qu'elle est.
#[cfg(windows)]
#[test]
fn a_drive_relative_path_is_refused_even_under_the_current_directory() -> TestResult {
    let courant = std::env::current_dir()?;
    // Le lecteur est celui du répertoire courant, quel qu'il soit : le
    // runner de la CI publique travaille sur `D:` (SV-517), et `C:x.txt`
    // y suivrait le répertoire caché d'un autre lecteur, hors de la
    // racine, si bien que le refus tomberait pour la mauvaise raison.
    let Some(std::path::Component::Prefix(prefix)) = courant.components().next() else {
        return Err(format!("répertoire courant sans lecteur : {}", courant.display()).into());
    };
    let std::path::Prefix::Disk(letter) = prefix.kind() else {
        return Err(format!(
            "répertoire courant hors d'un lecteur : {}",
            courant.display()
        )
        .into());
    };
    let relatif = format!("{}:x.txt", char::from(letter));
    // L'oracle : la forme que le système résout tombe sous la racine.
    assert!(
        std::path::absolute(&relatif)?.starts_with(&courant),
        "{relatif}"
    );
    let roots = Roots::declare(std::slice::from_ref(&courant))?;
    assert!(!Path::new(&relatif).is_absolute());
    let refused = checked(&ToolPath(relatif), &roots, "path")
        .err()
        .ok_or("forme relative au lecteur acceptée")?;
    assert_eq!(refused.code, "path_outside_roots");
    Ok(())
}

/// Un chemin verbatim (`\\?\`) qui remonte : il préfixe textuellement la
/// racine canonique, composant par composant, et désigne pourtant un fichier
/// hors d'elle. Une comparaison de préfixe posée sur le chemin reçu au lieu
/// du chemin résolu l'accepterait.
///
/// Le chemin est assemblé à la main, jamais par `Path::join` : mesuré,
/// `push("..")` sur un chemin verbatim **retire** le dernier composant au
/// lieu de l'ajouter, si bien qu'un `join` rendrait la cible déjà résolue et
/// le test n'éprouverait plus rien.
#[cfg(windows)]
#[test]
fn a_verbatim_path_that_climbs_out_of_a_root_is_refused() -> TestResult {
    let ground = Ground::new()?;
    let verbatim = fs::canonicalize(&ground.racine)?;
    let sortie = PathBuf::from(format!(r"{}\..\dehors\réel.txt", verbatim.display()));
    // L'oracle : ce chemin préfixe bien la racine, composant par composant.
    assert!(sortie.starts_with(&verbatim), "{}", sortie.display());
    assert_eq!(ground.refusal(&sortie)?.code, "path_outside_roots");
    Ok(())
}

/// Un flux de données alternatif tombe sous la racine, s'écrit sans erreur,
/// et n'apparaît dans aucun listage : une sortie de rendu dirigée là
/// écrirait des octets que rien ne montre.
#[cfg(windows)]
#[test]
fn an_alternate_data_stream_is_refused() -> TestResult {
    let ground = Ground::new()?;
    fs::write(ground.racine.join("sortie.mp4"), b"porteur")?;
    let flux = ground.racine.join("sortie.mp4:flux");
    // L'oracle : sans la règle, ce chemin serait bien sous la racine.
    assert!(fs::write(&flux, b"invisible").is_ok());
    assert!(fs::canonicalize(&flux)?.starts_with(fs::canonicalize(&ground.racine)?));
    assert_eq!(ground.refusal(&flux)?.code, "path_outside_roots");
    Ok(())
}

/// Les noms de périphérique DOS : aucune liste noire, et la mesure dit
/// pourquoi il n'en faut pas.
///
/// Mesuré au niveau Rust, dans un répertoire ordinaire de ce poste :
/// `<racine>\CON`, `<racine>\PRN`, `<racine>\AUX`, `<racine>\NUL.mp4`,
/// `<racine>\com1.mp4` et `<racine>\CON.mp4` sont des **fichiers
/// ordinaires** — `File::create` réussit, `fs::metadata` rend sept octets,
/// `read_dir` les liste, `read_to_string` les relit, et
/// `fs::canonicalize` rend un chemin sous la racine. Une liste noire
/// refuserait donc des noms légitimes.
///
/// `<racine>\NUL` seul est le périphérique : `fs::canonicalize` rend
/// `InvalidInput` (`os error 87`), `fs::metadata` échoue, `read_dir` ne le
/// liste pas, et l'écriture disparaît. Ce n'est pas une évasion — aucune
/// racine n'est franchie —, mais un rendu dirigé là se dirait abouti sans
/// rien écrire sous la racine. La règle « un échec qui n'est pas
/// `NotFound` refuse » (`roots/resolve.rs`) ferme ce puits **sans nommer
/// aucun nom**, et c'est ce que ce test garde.
#[cfg(windows)]
#[test]
fn a_device_name_is_refused_only_when_it_resolves_to_the_device() -> TestResult {
    let ground = Ground::new()?;
    for nom in ["CON", "PRN", "AUX", "NUL.mp4", "com1.mp4", "CON.mp4"] {
        let chemin = ground.racine.join(nom);
        // L'oracle : c'est bien un fichier ordinaire sur ce poste.
        fs::write(&chemin, b"contenu")?;
        assert_eq!(fs::read_to_string(&chemin)?, "contenu", "{nom}");
        assert_eq!(ground.judge(&chemin)?.as_path(), chemin, "{nom}");
    }
    let puits = ground.racine.join("NUL");
    // L'oracle : celui-ci ne se résout pas, et ce n'est pas un `NotFound`.
    let refus = fs::canonicalize(&puits)
        .err()
        .ok_or("« NUL » s'est résolu : la mesure du poste a changé")?;
    assert_ne!(refus.kind(), std::io::ErrorKind::NotFound, "{refus:?}");
    assert_eq!(ground.refusal(&puits)?.code, "path_outside_roots");
    Ok(())
}

/// La remontée d'ancêtres est plafonnée : le travail d'un appel ne croît
/// pas indéfiniment avec ce que l'agent écrit.
///
/// Mesuré : deux appels système par niveau inexistant, 2,7 s pour mille
/// résolutions à soixante-quatre niveaux. Au-delà du plafond, le refus est
/// immédiat — et c'est le même refus que tous les autres.
#[test]
fn a_path_deeper_than_the_climb_allows_is_refused() -> TestResult {
    let ground = Ground::new()?;
    let mut profond = ground.racine.clone();
    for rang in 0..200 {
        profond.push(format!("n{rang}"));
    }
    assert_eq!(ground.refusal(&profond)?.code, "path_outside_roots");
    Ok(())
}
