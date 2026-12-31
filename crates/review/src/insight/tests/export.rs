//! Les exports des réseaux (SV-440), sur des fichiers d'exemple écrits
//! ici : les colonnes que `docs/analyse/exports-reseaux.md` décrit, en
//! anglais et en français, reliées aux posts connus par lien, par
//! identifiant ou par date et titre.

use crate::insight::export::{Imported, Known, Refusal, import};
use crate::insight::watch::Watch;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Vendredi 15 janvier 2027, 9 h à Paris.
const AT: i64 = 1_800_000_000;
const DAY: i64 = 86_400;

/// Un post connu, publié à `AT` sauf dit autrement.
const fn known<'a>(key: &'a str, network: &'a str, link: &'a str, text: &'a str) -> Known<'a> {
    Known {
        key,
        network,
        at: AT,
        link,
        text,
    }
}

/// Les statistiques du seul post relié.
fn only(imported: &Imported) -> Result<&Watch, String> {
    match imported.matched.as_slice() {
        [(_, watch)] => Ok(watch),
        other => Err(format!("un post relié attendu, {} trouvés", other.len())),
    }
}

const YOUTUBE: &str = "Content,Video title,Video publish time,Duration,Views,Watch time (hours),\
Subscribers,Average view duration,Average percentage viewed (%),Stayed to watch (%),Average views per viewer
Total,,,,12000,30.1,12,0:00:21,71.2,,
abcDEF12345,Pourquoi tes crêpes ratent ?,\"Jan 15, 2027\",34,10000,25.5,9,0:00:24,70.6,78.5,1.32
";

#[test]
fn a_youtube_studio_table_links_by_video_id_and_skips_the_total_row() -> TestResult {
    let posts = [known(
        "p-1",
        "youtube",
        "https://www.youtube.com/shorts/abcDEF12345",
        "",
    )];
    let imported = import(YOUTUBE.as_bytes(), &posts)?;
    assert_eq!(imported.network, Some("youtube"));
    assert_eq!(imported.rows, 1, "la ligne Total ne dit aucun post");
    let watch = only(&imported)?;
    assert_eq!(imported.matched[0].0, "p-1");
    assert_eq!(watch.seconds, Some(24.0));
    assert_eq!(watch.percent, Some(70.6));
    assert_eq!(watch.chose, Some(78.5));
    assert_eq!(watch.rewatch, Some(1.32));
    assert_eq!(watch.followers, Some(9.0));
    Ok(())
}

#[test]
fn unknown_columns_are_ignored_and_named() -> TestResult {
    let posts = [known("p-1", "youtube", "https://youtu.be/abcDEF12345", "")];
    let imported = import(YOUTUBE.as_bytes(), &posts)?;
    assert_eq!(
        imported.ignored,
        ["Duration", "Views", "Watch time (hours)"]
    );
    assert_eq!(only(&imported)?.seconds, Some(24.0));
    Ok(())
}

#[test]
fn a_french_export_with_semicolons_bom_and_decimal_commas_links_by_date_and_title() -> TestResult {
    let file = "\u{feff}Contenu;Titre de la vidéo;Heure de publication de la vidéo;Vues;\
Durée moyenne de visionnage;Pourcentage moyen regardé (%)\n\
zzzzzzzzzzz;Pourquoi tes crêpes ratent ?;15 janv. 2027;1 234;0:45;62,5 %\n";
    let posts = [
        known(
            "p-1",
            "youtube",
            "",
            "Pourquoi tes crêpes ratent ? #cuisine",
        ),
        Known {
            at: AT - 3 * DAY,
            ..known(
                "p-2",
                "youtube",
                "",
                "Pourquoi tes crêpes ratent ? #cuisine",
            )
        },
    ];
    let imported = import(file.as_bytes(), &posts)?;
    let watch = only(&imported)?;
    assert_eq!(
        imported.matched[0].0, "p-1",
        "le même titre trois jours avant n'est pas lui"
    );
    assert_eq!(watch.seconds, Some(45.0));
    assert_eq!(watch.percent, Some(62.5));
    Ok(())
}

#[test]
fn a_tiktok_export_links_by_video_link_and_reads_traffic_sources() -> TestResult {
    let file = "Video link,Video title,Post time,Total views,Average watch time,\
Watched full video (%),New followers,For You,Personal profile,Search,Sound
https://www.tiktok.com/@cuisine/video/7312345678901234567?is_from_webapp=1,Crêpes,\
2027-01-15 09:00:00,\"12,345\",8.4s,21.5%,14,81.2%,6.1%,9.9%,2.8%
";
    let link = "https://tiktok.com/@cuisine/video/7312345678901234567";
    let imported = import(file.as_bytes(), &[known("p-1", "tiktok", link, "")])?;
    assert_eq!(imported.network, Some("tiktok"));
    let watch = only(&imported)?;
    assert_eq!(watch.seconds, Some(8.4));
    assert_eq!(watch.completion, Some(21.5));
    assert_eq!(watch.followers, Some(14.0));
    assert_eq!(watch.sources.len(), 4);
    assert_eq!(watch.main_source(), Some("Pour toi"));
    Ok(())
}

/// `text` en UTF-16 petit-boutiste avec son BOM, comme un tableur
/// l'écrit en « texte Unicode ».
fn utf16(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    bytes
}

#[test]
fn an_instagram_export_in_utf16_with_tabs_links_by_permalink() -> TestResult {
    let file = "Post ID\tAccount username\tDescription\tPublish time\tPermalink\tPost type\t\
Views\tFollows\tAverage watch time (sec)\n\
17900000000000001\tchef.maison\tCrêpes\t01/15/2027 09:00\thttps://www.instagram.com/reel/C1abcDEF/\t\
Reel\t5400\t3\t6,2\n";
    let link = "https://instagram.com/reel/C1abcDEF";
    let imported = import(&utf16(file), &[known("p-1", "instagram", link, "")])?;
    assert_eq!(imported.network, Some("instagram"));
    let watch = only(&imported)?;
    assert_eq!(watch.seconds, Some(6.2));
    assert_eq!(watch.followers, Some(3.0));
    Ok(())
}

#[test]
fn a_windows_1252_export_keeps_its_accented_labels() -> TestResult {
    let file = "Contenu;Durée moyenne de visionnage\nabcDEF12345;0:30\n";
    let latin: Vec<u8> = file
        .chars()
        .map(|c| u8::try_from(u32::from(c)))
        .collect::<Result<_, _>>()?;
    let posts = [known(
        "p-1",
        "youtube",
        "https://youtube.com/watch?v=abcDEF12345&t=3",
        "",
    )];
    let imported = import(&latin, &posts)?;
    assert_eq!(only(&imported)?.seconds, Some(30.0));
    Ok(())
}

#[test]
fn a_line_without_a_known_post_is_listed_with_its_line_and_date() -> TestResult {
    let posts = [known(
        "p-1",
        "youtube",
        "https://youtube.com/shorts/autre123456",
        "",
    )];
    let imported = import(YOUTUBE.as_bytes(), &posts)?;
    assert!(imported.matched.is_empty());
    let [stray] = imported.strays.as_slice() else {
        return Err("une ligne sans post attendue".into());
    };
    assert_eq!(stray.line, 3);
    assert_eq!(stray.name, "Pourquoi tes crêpes ratent ?");
    assert_eq!(stray.date, "Jan 15, 2027");
    assert!(!stray.several);
    Ok(())
}

#[test]
fn a_line_that_two_posts_fit_is_left_without_a_post() -> TestResult {
    let file = "Video title,Video publish time,Average view duration\nCrêpes ratées du dimanche,2027-01-15,0:12\n";
    let text = "Crêpes ratées du dimanche";
    let posts = [
        known("p-1", "youtube", "", text),
        known("p-2", "youtube", "", text),
    ];
    let imported = import(file.as_bytes(), &posts)?;
    assert!(imported.matched.is_empty());
    assert!(imported.strays.iter().all(|stray| stray.several));
    Ok(())
}

#[test]
fn a_post_of_another_network_is_not_taken_for_the_exported_one() -> TestResult {
    let file = "Video title,Video publish time,Average percentage viewed (%)\nCrêpes ratées du dimanche,2027-01-15,55\n";
    let posts = [known("p-1", "tiktok", "", "Crêpes ratées du dimanche")];
    let imported = import(file.as_bytes(), &posts)?;
    assert_eq!(imported.network, Some("youtube"));
    assert_eq!(imported.strays.len(), 1);
    Ok(())
}

#[test]
fn a_file_that_names_no_post_or_no_signal_is_refused() {
    let no_post = "Views,Average view duration\n10,0:12\n";
    assert_eq!(import(no_post.as_bytes(), &[]), Err(Refusal::NoPost));
    let no_signal = "Content,Video title,Views\nabcDEF12345,Crêpes,10\n";
    assert_eq!(import(no_signal.as_bytes(), &[]), Err(Refusal::NoSignal));
    assert_eq!(import(b"", &[]), Err(Refusal::Empty));
}
