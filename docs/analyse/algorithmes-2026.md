# Ce que les algorithmes récompensent en 2026

Synthèse de recherche (décembre 2026) qui guide l'analyse des contenus
(SV-435 à SV-438) et le contrôle avant publication (SV-439).

**Avertissement.** Les plateformes publient peu. La plupart des chiffres
qui circulent viennent de blogs d'outils marketing, se contredisent et ne
citent pas de source. Seuls quelques points sont étayés par une source
primaire (déclarations d'Adam Mosseri pour Instagram, code publié de X).
Svarog s'appuie donc sur les **tendances qui font consensus**, jamais sur
un seuil chiffré présenté comme officiel, et mesure ce qui marche **sur les
posts de l'utilisateur lui-même**.

## Ce qui fait consensus, toutes plateformes

| Signal | Ce qu'on en sait | Ce que Svarog peut mesurer |
|---|---|---|
| Temps de visionnage, taux de complétion, revisionnages | Premier signal cité pour TikTok, Reels et Shorts. Instagram regarde à la fois le pourcentage vu et les secondes vues. | Pas par Buffer : seulement par import des statistiques des plateformes (SV-440). |
| Les premières secondes | La décision de rester ou de passer se prend dans les ~3 premières secondes ; l'image d'ouverture *est* l'accroche ; pas de logo ni de salutation au début. | Oui, depuis le projet : texte et parole des 3 premières secondes, mouvement, coupe. |
| Partages et envois en message privé | Instagram : « sends per reach » cité par Mosseri parmi les trois chiffres à suivre (janvier 2025). | Partages ÷ vues, par Buffer. |
| Enregistrements | Signal secondaire constant. | Enregistrements ÷ vues, par Buffer. |
| Réponses et conversation | X : les réponses pèsent bien plus qu'un « j'aime » dans les poids publiés. LinkedIn : conversation réelle et temps passé. | Commentaires ÷ vues, par Buffer. |
| Lecture sans le son | Une grande part des vidéos est regardée muette : le texte à l'écran porte le message. | Oui : sous-titres et titres présents ou non. |
| Recherche dans les réseaux | TikTok indexe la parole, le texte à l'écran, la légende et les hashtags ; mettre le mot-clé tôt et de façon cohérente. | Oui : transcription, titres, légende du post. |
| Originalité | Instagram dé-classe les reposts non transformés et les filigranes d'autres plateformes ; YouTube lie la monétisation à l'originalité. Une étiquette IA déclarée ne semble pas pénaliser la portée (sauf LinkedIn pour le contenu générique). | Oui : même vidéo publiée telle quelle sur plusieurs réseaux, filigrane d'une autre plateforme. |

## Par plateforme

- **TikTok** : complétion, revisionnage et vitesse d'engagement des
  premières heures ; un test d'abord auprès d'un petit public avant
  élargissement. Recherche de plus en plus importante.
- **Instagram Reels** : temps de visionnage, envois par portée, « j'aime »
  par portée ; originalité. Un Reel est classé viewer par viewer.
- **YouTube Shorts** : la part « a choisi de regarder » (anciennement
  *viewed vs swiped away*) et le pourcentage moyen vu ; une boucle propre
  peut dépasser 100 %.
- **X** : algorithme du fil « Pour vous » publié ; réponses, citations et
  partages pèsent nettement plus que les « j'aime ».
- **LinkedIn** : temps passé, cohérence du sujet, conversation ; les
  carrousels de documents restent souvent cités devant la vidéo.

## Ce que Svarog en fait

1. **Avant de publier** (SV-439) : un contrôle du montage fondé sur les
   points de consensus ci-dessus, présenté comme des conseils, jamais comme
   des règles des plateformes.
2. **Après publication** (SV-435 à SV-438) : des facteurs mesurés sur les
   posts de l'utilisateur, comparés à son propre compte, avec preuve.
3. **Les chiffres qui manquent à Buffer** (SV-440) : rétention et
   « a choisi de regarder » importés des exports des plateformes.

### Les approximations du contrôle avant publication (SV-439)

Deux points du contrôle demandent un chiffre que les plateformes ne
publient pas. Svarog prend ceux des guides cités plus bas, et chaque
conseil le dit (« sans valeur officielle », « zones approchées ») :

- **plage de durée usuelle** : 15 à 60 s pour TikTok, Shorts et le carré,
  15 à 90 s pour Reels. Ce n'est pas la durée qu'un réseau accepte
  (`crates/mcp/src/tools/render/networks.json` dit celle-là, avec ses
  sources officielles), mais celle que les guides citent pour être poussé ;
  un constat mesuré sur les posts de l'utilisateur la remplace ;
- **zones couvertes par l'interface** : le haut (10 %), le bas (20 % pour
  TikTok et Reels, 25 % pour Shorts) et le bord droit (12 à 15 %) de
  l'image, d'après les gabarits qui circulent ; les applications les
  déplacent d'une version à l'autre.

## Sources consultées (décembre 2026)

- [Hootsuite — How the TikTok algorithm works in 2026](https://blog.hootsuite.com/tiktok-algorithm/)
- [Socialync — TikTok algorithm 2026](https://www.socialync.io/blog/tiktok-algorithm-2026-what-works-now)
- [Buzzwire — Instagram algorithm 2026](https://buzzwire.io/blog/instagram-algorithm)
- [Clyper — Instagram Reels algorithm 2026](https://www.clyper.io/guides/instagram-reels-algorithm)
- [Wavevision — Viewed vs swiped away](https://www.wavevision.io/blog/youtube-shorts-viewed-vs-swiped-away)
- [Socialync — YouTube Shorts algorithm 2026](https://www.socialync.io/blog/youtube-shorts-algorithm-2026)
- [Terra Market Group — Short-form retention hooks 2026](https://www.terramarketgroup.com/blog/short-form-video-retention-hooks-2026-25-openers-and-testable-formulas)
- [Highstyle — Hook frameworks 2026](https://highstyle.ai/insights/viral-hook-frameworks)
- [SocialPilot — Social media algorithms, juin 2026](https://www.socialpilot.co/blog/social-media-algorithm)
- [Viraly — AI content labels 2026](https://viraly.io/blog/ai-content-label)
- [TechCrunch — X open sources its ranking algorithm (août 2026)](https://techcrunch.com/2026/08/13/x-open-sources-its-ranking-algorithm-letting-users-see-if-theyve-been-shadowbanned/)
- [Hootsuite — LinkedIn algorithm 2026](https://blog.hootsuite.com/linkedin-algorithm/)
- [Metricool — TikTok SEO 2026](https://metricool.com/tiktok-seo/)
