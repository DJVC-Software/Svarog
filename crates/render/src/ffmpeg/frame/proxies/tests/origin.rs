//! Ce que l'appelant **apprend** de l'aperçu : [`Read`], et sur quoi
//! elle se calcule.
//!
//! À part du fichier voisin, qui juge **quel fichier le graphe ouvre**.
//! Ici, la question est l'inverse : le graphe a ouvert ce qu'il a ouvert,
//! et ce qui se garde est que l'appelant en reçoive une description
//! vraie. Une interface de montage en fait un badge (`preview.rs`), et
//! la colonne « origine » de `docs/perf/render.md` la relit.
//!
//! **Deux gardes, et chacune ferme le défaut à elle seule** : la fenêtre
//! ne présente que les médias qu'elle joue, et `read_by` croise les
//! proxys substitués avec les entrées du graphe. Les tenir séparément
//! est ce qui empêche de perdre l'une en silence.

use super::*;

/// `read_by` NE LIT QUE LES ENTRÉES DU GRAPHE, jamais la liste des
/// substitutions.
///
/// Le cas se monte à la main, et c'est assumé : `presented()` ne juge
/// aujourd'hui que les médias que la fenêtre joue, donc tout proxy
/// substitué est un proxy ouvert et les deux lectures coïncident.
/// Celle-ci est la moitié du contrat qui survivrait à un compilateur
/// cessant d'ouvrir une entrée de la fenêtre — une branche élaguée, une
/// piste muette —, et à une présentation qui s'élargirait.
///
/// Deux clauses, et il en faut deux. Mutation qui fait tomber la
/// première : rendre `substituted()`. Mutation qui fait tomber la
/// seconde : rendre `Read::Source` sans regarder.
#[test]
fn an_origin_is_read_from_the_inputs_and_not_from_the_substitutions() -> TestResult {
    let (timeline, media) = simple_cut((1_920, 1_080))?;
    let wanted = wanted(&timeline, SECOND, width(480)?)?;
    let fonts = FontIndex::default();
    let assets = Assets {
        media: &media,
        fonts: &fonts,
        effects: crate::EffectBook::none(),
    };
    // Le graphe de la fenêtre à 3 s : une entrée, `b.mp4`.
    let graph = compile(&timeline, assets, Some(wanted.single.window), None)?;
    let elsewhere = Presented {
        index: Cow::Borrowed(&media),
        proxies: vec![PathBuf::from("a-proxy-540.mp4")],
    };
    assert_eq!(
        elsewhere.read_by(&graph),
        Read::Source,
        "un proxy substitué que le graphe n'ouvre pas a été annoncé lu"
    );
    let opened = Presented {
        index: Cow::Borrowed(&media),
        proxies: vec![PathBuf::from("b.mp4")],
    };
    assert_eq!(opened.read_by(&graph), Read::Proxy);
    Ok(())
}

/// L'ORIGINE EST CELLE DU GRAPHE, PAS CELLE DE L'INDEX.
///
/// Le premier média porte un proxy, le second n'en a pas — le montage
/// que la politique par défaut produit, une rushe 4K proxifiée à côté de
/// sources 1080p qui ne le sont pas. Chaque entrée est donc jugée pour
/// elle-même, et l'instant demandé décide de ce que l'appelant apprend :
/// le premier segment lit le proxy, le second lit sa source et **le
/// dit**.
///
/// C'est le défaut que ce test existe pour tenir : `read` calculé sur
/// l'index entier annonçait `Proxy` pour une trame lue à 100 % de
/// `b.mp4`, et le contrat de `Read::Proxy` — « au moins une entrée **du
/// graphe** » — était faux à chaque aperçu d'un tel projet. Aucune
/// épreuve ne pouvait le voir : toutes posaient le proxy sur le média
/// joué.
///
/// Mutations qui la font tomber : calculer `read` dans la fermeture de
/// `presented()` — la seconde moitié tombe, `Read::Proxy` étant posé sur
/// une entrée que la fenêtre ne joue pas ; présenter les médias hors de
/// la fenêtre — la troisième tombe.
///
/// Elle ne voit **pas** `read_by` remplacé par `substituted()` : la
/// fenêtre ne présente aujourd'hui que les médias que le graphe ouvre,
/// donc les deux coïncident. C'est la voisine ci-dessus qui tient cette
/// moitié-là, et il faut bien les deux — chacune ferme le défaut à elle
/// seule, et le perdre en silence est ce qu'on refuse.
#[test]
fn the_origin_is_what_the_graph_opened_not_what_the_index_carries() -> TestResult {
    let dir = temp_dir("par-entree")?;
    let (timeline, mut media) = simple_cut((1_920, 1_080))?;
    let first = *medias_of(&timeline)?.first().ok_or("premier média")?;
    let proxy = proxy_of(&media, first, &dir, (POLICY, true))?;
    media.set_proxy(first, proxy.clone())?;
    // Le premier segment joue le média proxifié.
    let (inputs, read) = opened((&timeline, &media), (FIRST, width(480)?))?;
    assert_eq!(inputs, vec![Input::File(proxy)]);
    assert_eq!(read, Read::Proxy);
    // Le second ne joue que `b.mp4`, qui n'a pas de proxy : la trame est
    // lue **intégralement** de sa source, et l'origine le dit.
    let (inputs, read) = opened((&timeline, &media), (SECOND, width(480)?))?;
    assert_eq!(inputs, vec![Input::File(PathBuf::from("b.mp4"))]);
    assert_eq!(
        read,
        Read::Source,
        "un aperçu lu de la source a été annoncé « proxy »"
    );
    // Et le média hors fenêtre n'est même pas jugé : un `Path::is_file()`
    // par média importé, à chaque trame, pour un budget de 300 ms.
    let fonts = FontIndex::default();
    let presented = presented(
        (&timeline, &media),
        &wanted(&timeline, SECOND, width(480)?)?,
        POLICY,
    );
    let assets = Assets {
        media: presented.index(),
        fonts: &fonts,
        effects: crate::EffectBook::none(),
    };
    let whole = compile(&timeline, assets, None, None)?;
    assert_eq!(
        whole.inputs,
        vec![
            Input::File(PathBuf::from("a.mp4")),
            Input::File(PathBuf::from("b.mp4"))
        ],
        "un média que la fenêtre ne joue pas a été présenté"
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}
