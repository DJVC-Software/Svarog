# Recherche pour le moteur d'analyse (décembre 2026)

Synthèse de recherche pour la prochaine version du moteur décrit dans
`moteur.md`. Elle complète `algorithmes-2026.md` (ce que les plateformes
récompensent) par **les méthodes** : comment estimer proprement, prévoir
tôt, lire la rétention, expérimenter, détecter les ruptures et rapporter
sans tromper.

Échelle de force de la preuve employée ici :

- **forte** : résultat établi, répliqué, ou source primaire sans ambiguïté
  (code publié, page d'aide officielle, article de référence) ;
- **moyenne** : un article sérieux, ou une déclaration primaire non chiffrée ;
- **faible** : une seule étude sur un domaine voisin, ou un rapport de presse
  sur une source primaire que je n'ai pas lue ;
- **consensus non sourcé** : ce que répètent les blogs d'outils marketing,
  signalé comme tel et jamais présenté comme un fait.

Contexte constant : un créateur a de 20 à 500 posts sur 1 à 5 comptes. Toute
recommandation ci-dessous doit tenir avec **n = 30** et rester déterministe
en Rust pur.

---

## 1. Petits effectifs et confusion entre facteurs

### 1.1 Le problème du moteur actuel

Les comparaisons univariées confondent les facteurs qui vont ensemble : si
les vidéos à accroche « Question » sont aussi les plus courtes et publiées
le soir, l'écart attribué à l'accroche appartient peut-être à la durée ou à
l'heure. De plus, avec des dizaines de facteurs × niveaux × découpages, des
écarts « significatifs » apparaissent par hasard, et ceux qui passent le
filtre sont **systématiquement exagérés**.

- **Erreurs de type S et M** (Gelman et Carlin, 2014) : quand la puissance
  est faible, un résultat significatif peut avoir le mauvais signe (24 % de
  risque dans leur exemple) et exagère l'effet réel d'un facteur souvent
  supérieur à 2. Preuve **forte** (résultat mathématique, très cité).
  Source : <https://sites.stat.columbia.edu/gelman/research/published/PPS551642_REV2.pdf>
- C'est exactement la situation de Svarog : 5 posts par côté, seuil de 15 %,
  sélection du plus fort. Les constats affichés sont des « gagnants » d'un
  tri, donc gonflés (malédiction du vainqueur).

### 1.2 Rétrécissement : ridge et Bayes empirique

- **Stein, Efron et Morris** : rétrécir chaque estimation vers la moyenne
  commune bat l'estimation séparée pour *chaque* unité dès qu'il y en a au
  moins trois ; démonstration célèbre sur les moyennes au bâton. Preuve
  **forte**. Sources : Efron et Morris, JASA 1975
  (<https://www.medicine.mcgill.ca/epidemiology/hanley/bios602/MultilevelData/EfronMorrisJASA1975.pdf>) ;
  field test de Brown 2008 (<https://arxiv.org/abs/0803.3697>).
- **Ridge** (Hoerl et Kennard, 1970,
  <https://doi.org/10.1080/00401706.1970.10488634>) = régression linéaire
  avec a priori gaussien centré sur 0 ; solution fermée
  `β = (XᵀX + Λ)⁻¹ Xᵀy`, covariance a posteriori `σ²(XᵀX + Λ)⁻¹`.
  Déterministe, une décomposition de Cholesky d'une matrice p × p (p ≤ ~80) :
  trivial en Rust pur.
- **Comparaisons multiples dans un modèle hiérarchique** : Gelman, Hill et
  Yajima (2012) montrent que le pooling partiel règle l'essentiel du problème
  des comparaisons multiples, parce qu'il rétrécit les estimations
  au lieu d'élargir les intervalles. Preuve **forte** (argument théorique et
  exemples). Source :
  <http://www.stat.columbia.edu/~gelman/research/published/multiple2f.pdf>
- **Choix de la variance a priori** : Gelman (2006),
  <https://doi.org/10.1214/06-BA117A> — avec peu de groupes (1 à 5 comptes),
  la variance entre groupes est mal estimée ; il faut un a priori
  faiblement informatif (demi-normale ou demi-Cauchy) plutôt qu'une
  estimation libre qui s'effondre à zéro.

**Ce que Svarog devrait faire**

1. **Un modèle multivarié unique** à côté des constats univariés :
   - variable expliquée : `y = ln(vues / médiane des 20 posts précédents)`
     (la performance relative actuelle, en log : effets multiplicatifs,
     queue lourde domptée) ; pour les posts trop jeunes, `y` vient de la
     prévision de la section 2, avec sa variance en plus ;
   - variables : indicatrices de chaque niveau de facteur (codage « écart à
     la moyenne », pas de niveau de référence arbitraire), `ln(durée)`,
     coupes/min et son carré (voir §3, relation en U), heure en
     sinus/cosinus, et un terme d'âge du compte (voir 1.5) ;
   - **ridge par groupe** : une pénalité `λ_g` par famille de facteurs
     (heure, durée, accroche, format, hashtags, mots, montage…). Les mots et
     les hashtags, nombreux et rares, reçoivent une pénalité plus forte.
2. **Réglage des pénalités** : soit par maximum de vraisemblance marginale
   (Bayes empirique, « type II »), soit par validation croisée
   leave-one-out **en forme fermée** (statistique PRESS : `eᵢ / (1 − hᵢᵢ)`),
   sur une grille fixe de 12 valeurs de λ. Les deux sont déterministes.
   Plancher : λ jamais si petit que les degrés de liberté effectifs
   `tr(H)` dépassent n/8.
3. **Pooling partiel par compte, réseau et niche** : écrire chaque effet
   comme `β_global + δ_réseau + δ_compte`, avec `δ ~ N(0, τ²)` ; c'est un
   ridge sur une matrice élargie (une colonne par facteur × réseau, etc.),
   donc la même machinerie. `τ` a priori : demi-normale d'échelle 0,3 en log
   (soit ±35 % d'écart typique entre réseaux), puis estimé si ≥ 3 groupes
   ont ≥ 30 posts chacun ; sinon gardé fixe. Un compte de 25 posts hérite
   ainsi de ce qu'on sait du créateur sur ses autres comptes, sans être
   écrasé.
4. **Robustesse aux viraux** : erreur de Student (ν = 4) par moindres
   carrés repondérés (IRLS, 20 itérations fixes) plutôt que gaussienne, ou à
   défaut `y` borné à ±ln(20). Un post ×40 ne doit pas fabriquer à lui seul
   un « effet ».
5. **Sortie** : pour chaque niveau, l'effet a posteriori (×1,22), un
   intervalle à 80 % et à 95 %, et `P(effet > 1)`. Les constats univariés
   actuels restent pour l'exploration, mais une **suggestion** ne naît que
   d'un effet multivarié dont `P(effet > 1) ≥ 0,9` *et* dont l'estimation
   rétrécie dépasse ±10 %.

### 1.3 Interactions

On ne dispose pas d'assez de posts pour explorer librement les
interactions : avec p facteurs, il y en a p²/2. La pratique établie est le
**principe de hiérarchie** : n'inclure une interaction que si ses effets
principaux sont là, et la pénaliser plus fortement (pénalité ×4 par rapport
aux effets principaux). Preuve **moyenne** (convention de modélisation
répandue, pas un théorème).

**Ce que Svarog devrait faire** : une liste **fermée** d'interactions
pré-déclarées, chacune activée au-dessus d'un effectif : format × réseau et
accroche × réseau (dès 60 posts avec ≥ 2 réseaux), durée × réseau (idem),
sous-titres × part de voix (dès 120 posts). Jamais d'interaction découverte
par recherche automatique.

### 1.4 Contrôle des fausses découvertes

- **Benjamini-Hochberg** (1995), <https://doi.org/10.1111/j.2517-6161.1995.tb02031.x> :
  contrôle la proportion attendue de fausses découvertes parmi les constats
  retenus. Valide sous dépendance positive (PRDS) ; sous dépendance
  quelconque, Benjamini-Yekutieli (2001,
  <https://doi.org/10.1214/aos/1013699998>), plus conservateur. Preuve
  **forte**.
- **Sélection stable** (Meinshausen et Bühlmann, 2010,
  <https://doi.org/10.1111/j.1467-9868.2010.00740.x>) : ne garder que ce qui
  est sélectionné dans la plupart des sous-échantillons. Preuve **forte**.

**Ce que Svarog devrait faire**

- Pour les constats univariés : convertir l'intervalle bootstrap en
  p-valeur bootstrap (proportion de rééchantillonnages du mauvais côté de
  ×1, ×2), puis **BH à q = 0,10** sur *l'ensemble* des tests réellement
  effectués dans l'analyse (tous découpages compris). Afficher « 312 écarts
  testés, 9 retenus ».
- Le découpage « par réseau et niche » multiplie les tests pour peu
  d'information : ne le tester que si le découpage parent est déjà retenu
  (test hiérarchique, à la manière de Yekutieli 2008).
- Pour le modèle multivarié : stabilité sur 100 demi-échantillons
  semés (SplitMix64 déjà présent) ; un effet n'est « solide » que s'il garde
  son signe dans ≥ 80 % d'entre eux.

### 1.5 Ancienneté, abonnés et dérive

- La médiane mobile des 20 posts précédents corrige déjà l'essentiel de la
  croissance du compte : c'est une forme de **CUPED** (Deng et al., 2013,
  <https://exp-platform.com/Documents/2013-02-CUPED-ImprovingSensitivityOfControlledExperiments.pdf>),
  où une covariable pré-traitement réduit la variance. Preuve **forte** pour
  le principe.
- TikTok déclare que le nombre d'abonnés et les succès passés **ne sont pas
  des facteurs directs** de recommandation (newsroom, 2020,
  <https://newsroom.tiktok.com/en-us/how-tiktok-recommends-videos-for-you/>).
  Mais les études observationnelles trouvent que la popularité du créateur
  est le premier prédicteur des vues (Ling et al., ICWSM 2022,
  <https://arxiv.org/abs/2111.02452>). Les deux sont compatibles : effet
  indirect (premier cercle de spectateurs) plutôt que bonus.
- **Biais de maturité** : un post de 2 jours n'a pas fini sa carrière ; le
  comparer à des posts de 60 jours biaise vers le bas tout ce qui est récent
  (et donc les facteurs adoptés récemment).

**Ce que Svarog devrait faire**

- Garder la médiane des 20 précédents, mais **la calculer sur des vues à âge
  égal** (vues à J+7, interpolées log-linéairement dans l'historique de
  points, comme Szabo et Huberman) : on compare alors des posts au même
  stade de vie.
- Ajouter au modèle `ln(abonnés au moment du post / abonnés médians des 20
  précédents)` quand l'historique d'abonnés existe (CSV des plateformes).
- Ajouter un **effet de période** (mois calendaire) en effet aléatoire
  rétréci : il absorbe les changements d'algorithme et la saisonnalité sans
  les attribuer au facteur à la mode ce mois-là.
- Exclure du modèle les posts de moins de 72 h, sauf via la prévision (§2)
  avec sa variance.

---

## 2. Prévision précoce des vues finales

### 2.1 Ce qu'on sait

- **Szabo et Huberman** (2008/2010, <https://arxiv.org/abs/0811.0405>) :
  `ln V(T) = ln V(t) + c(t,T) + ε`, avec une corrélation > 0,9 entre les
  vues log à 7 et 30 jours sur YouTube ; la variance de ε diminue quand t
  augmente. Preuve **forte** (très répliqué). Extension multivariée sur
  plusieurs points précoces : Pinto, Almeida et Gonçalves, WSDM 2013
  (<https://doi.org/10.1145/2433396.2433443>), meilleure que le modèle à un
  point.
- **SEISMIC** (Zhao et al., KDD 2015, <https://arxiv.org/abs/1506.02594>) :
  processus auto-excitant ; ~15 % d'erreur relative sur la taille finale
  d'une cascade Twitter après 1 h, et un diagnostic « sur-critique / sous-
  critique » à chaque instant. Preuve **forte** pour Twitter, mais il faut
  les instants des partages, que Buffer ne donne pas.
- **HIP** (Rizoiu et al., WWW 2017, <https://arxiv.org/abs/1602.06033>) :
  version « volumes » du processus de Hawkes, adaptée à des comptes agrégés
  (vues par jour), sépare la part exogène (promotion externe) de la réponse
  endogène. Preuve **moyenne** (YouTube long, pas court).
- **Classes dynamiques** (Crane et Sornette, PNAS 2008,
  <https://doi.org/10.1073/pnas.0803685105>) : les pics exogènes décroissent
  vite, les montées endogènes sont symétriques et lentes. Utile pour
  qualifier un décollage.
- **Peut-on prévoir un décollage ?** Cheng et al. (WWW 2014,
  <https://arxiv.org/abs/1403.4608>) : prédire si une cascade Facebook
  doublera, après 5 partages, donne 79,5 % d'exactitude (AUC 0,877) ; les
  traits **temporels** (vitesse des premiers partages) battent tous les
  autres. Preuve **forte**.
- **Limite a priori** : avant toute donnée de diffusion, même avec tout le
  contenu et l'auteur, les meilleurs modèles expliquent moins de la moitié de
  la variance de la taille des cascades (Martin et al., WWW 2016,
  <https://arxiv.org/abs/1602.01013>). Preuve **forte**. Conséquence : la
  prévision utile vient des **premières heures**, pas du contenu.
- **Plateformes courtes** : sur Kuaishou (248 M vidéos), l'attention se
  concentre plus fort sur les vidéos de tête et les créateurs ordinaires ont
  plus de chances de faire un succès que sur les plateformes longues (Chen
  et al., 2024, <https://arxiv.org/abs/2410.16058>). Preuve **moyenne**.
  Variance plus forte → intervalles plus larges.
- **Intervalles honnêtes sans hypothèse de loi** : la prédiction conforme
  (Angelopoulos et Bates, <https://arxiv.org/abs/2107.07511>) donne une
  couverture garantie à partir des erreurs passées. Preuve **forte**.

### 2.2 Ce que Svarog devrait faire

1. **Modèle de base : Szabo-Huberman par compte et par âge.** Pour chaque
   âge d'observation `t ∈ {1, 2, 3, 6, 12, 24, 48 h, 3 j, 7 j}` et chaque
   réseau, estimer `c(t)` = médiane de `ln V(30 j) − ln V(t)` sur les posts
   passés du compte (au moins 15), sinon du créateur sur ce réseau, sinon
   une valeur a priori par réseau ; rétrécir l'estimation du compte vers
   celle du réseau par Bayes empirique (même formule que §1.2). Interpoler
   `V(t)` en log entre les points relevés.
2. **Variante à deux points** (Pinto) : ajouter la pente récente
   `ln V(t) − ln V(t/2)` comme seconde variable ; elle porte la vitesse, le
   trait le plus prédictif selon Cheng et al.
3. **Intervalle** : quantiles 10 % et 90 % des résidus passés au même âge
   (conforme « split », déterministe). Avec moins de 20 résidus, l'afficher
   comme « fourchette large » sans chiffres trompeurs.
4. **Repérer un décollage** : à chaque relevé, le **centile de trajectoire**
   = rang de `ln V(t)` parmi les posts passés du compte au même âge.
   « Démarre fort » si centile ≥ 90 **et** la vitesse horaire des 3
   dernières heures ne décroît pas (rapport ≥ 0,8 à celle des 3 heures
   d'avant), ce qui distingue une montée endogène d'un pic qui retombe
   (Crane et Sornette). Ne jamais l'annoncer avant 2 relevés.
5. **Seconde vague** : les vidéos courtes ressortent parfois des jours
   après. Si le taux journalier remonte au-dessus de 2× sa valeur de la
   veille après J+3, signaler « relance » (exogène probable : repartage,
   recherche) au lieu de recalculer silencieusement.
6. **Hawkes/HIP** : en option plus tard. Avec des relevés quotidiens après
   J+2 et pas d'horodatage des partages, le gain sur Szabo-Huberman est
   incertain ; à n'ajouter que si un backtest sur les données réelles du
   créateur le justifie (erreur absolue médiane en log au moins 10 % plus
   basse).
7. **Mesure de la qualité** : publier dans l'écran la précision réelle du
   compte (« à 6 h, nos prévisions tombent dans la fourchette 8 fois sur
   10 »), recalculée en continu. C'est le meilleur garde-fou contre la
   sur-confiance.

---

## 3. Ce que disent les articles sur la popularité des vidéos courtes

### 3.1 Ce qu'on sait

- **L'auteur domine le contenu.** Ling et al. (TikTok, 400 vidéos codées,
  ICWSM 2022, <https://arxiv.org/abs/2111.02452>) : le nombre d'abonnés est
  le premier prédicteur de la viralité ; ensuite le **cadre** (gros plan et
  plan moyen), la présence de **texte** et le point de vue. Preuve
  **faible à moyenne** (petit échantillon, 2021).
- **Les accroches textuelles : résultat nul.** Xu et Wang (Douyin, 3 392
  vidéos, Frontiers in Communication 2026,
  <https://www.frontiersin.org/journals/communication/articles/10.3389/fcomm.2026.1863794/full>) :
  24 traits de « hook » textuel ; R² hors échantillon ≈ 0 (0,26 en
  échantillon) ; un seul effet robuste après correction BH (titres concis et
  denses) ; l'engagement est dominé par l'exposition. Preuve **moyenne**,
  méthodologie exemplaire (BH, permutation, SHAP, contrôles de covariables) —
  c'est le genre de prudence que Svarog doit avoir.
- **Intensité sensorielle en U inversé.** Modèle de « Message Sensation
  Value » (1 200 vidéos annotées, validé sur 14 492 vidéos de trois
  plateformes, arXiv 2026, <https://arxiv.org/abs/2604.19995>) : plus de
  stimulation (rythme, coupes, intensité) augmente l'engagement sensoriel,
  mais l'engagement comportemental est maximal à un niveau **modéré**.
  Preuve **moyenne** (prépublication). Conséquence directe : coupes/min ne
  doit pas entrer en linéaire.
- **Durée et pourcentage vu.** Le pourcentage moyen vu dépend
  mécaniquement de la durée ; une fois calibré par la durée, il reflète la
  qualité et se prédit bien depuis le contenu et la chaîne (R² ≈ 0,77–0,79
  ; Wu, Rizoiu et Xie, ICWSM 2018, <https://arxiv.org/abs/1709.02541>).
  Preuve **forte** (5,3 M vidéos YouTube). Industrie : Kuaishou corrige ce
  biais de durée par quantiles de temps vu à l'intérieur de tranches de
  durée (D2Q, Zhan et al., KDD 2022, <https://arxiv.org/abs/2206.06003>).
- **Concours SMP** (Flickr, <https://arxiv.org/abs/2405.10497>) : les
  meilleures équipes plafonnent vers une corrélation de rang de 0,7 avec
  des ensembles combinant utilisateur, image, texte et temps ; l'article ne
  publie pas la part de chaque famille. Preuve **moyenne**, domaine voisin
  (photos).
- **Grands jeux de données** : MicroLens (1 M vidéos, 1 G d'interactions,
  <https://arxiv.org/abs/2309.15379>) et KuaiRand (exposition aléatoire,
  <https://arxiv.org/abs/2208.08696>) servent à la recommandation, pas à
  dire « quel trait de montage paie ». Aucun article trouvé qui isole
  proprement l'effet causal du rythme des coupes ou des 3 premières secondes
  sur les vues entre niches.
- **Lecture sans le son, accroche en 3 s, sous-titres** : consensus des
  blogs et des plateformes, mais **aucune** mesure publique robuste de leur
  effet sur les vues. Consensus non sourcé.

### 3.2 Ce qu'il faut en retenir

1. Les traits de contenu expliquent **peu** de variance entre créateurs, et
   leurs effets **varient** d'une niche à l'autre. Il n'existe pas de poids
   universels publiables.
2. À l'intérieur d'un compte, une fois l'auteur fixé, ils peuvent compter :
   c'est exactement ce que la performance relative isole.
3. Les relations sont souvent **non linéaires** (rythme, durée).

### 3.3 Ce que Svarog devrait faire

- Les a priori du modèle restent **centrés sur zéro** pour tous les traits
  de contenu ; aucune valeur publiée ne justifie de les décaler.
- Coder le rythme des coupes et la durée en **trois tranches** (ou un terme
  quadratique rétréci) pour laisser apparaître un optimum intérieur ; le
  dire à l'utilisateur comme « ton rythme le plus efficace est autour de 18
  à 25 coupes/min », jamais « plus de coupes = mieux ».
- Traits du montage à ajouter au modèle, car Svarog les connaît et que la
  littérature les cite : **visage à l'écran dans la première seconde**,
  **plan serré** (cadre), **texte à l'écran dans les 3 premières s**,
  **parole dans la première seconde**, débit de parole (mots/s), coupes
  calées sur le tempo, part de voix. Chacun en effet rétréci, groupe
  « montage ».
- Ne jamais afficher un « score de viralité » prédit depuis le contenu
  seul : Martin et al. et Xu et Wang montrent qu'il serait surtout du bruit.

---

## 4. Rétention

### 4.1 Ce qu'on sait

- **Normalisation par la durée** : métrique d'« engagement relatif » = rang
  du pourcentage moyen vu parmi les vidéos de même durée (Wu, Rizoiu et Xie,
  2018, carte publiée : <https://github.com/avalanchesiqi/youtube-engagement>).
  Stable dans le temps et corrélée à la qualité. Preuve **forte**.
- **YouTube** compare officiellement la rétention à celle de **vos 10
  dernières vidéos de durée similaire** (« typical retention ») et à toutes
  les vidéos YouTube de durée similaire ; l'« intro » = part encore là après
  30 s (long format). Source primaire :
  <https://support.google.com/youtube/answer/9314415?hl=en>. Preuve
  **forte** que la plateforme elle-même normalise par la durée.
- **YouTube Shorts** : « Viewed vs. swiped away » (« a choisi de
  regarder ») = part des présentations dans le flux où le spectateur reste,
  hors boucles. Source primaire :
  <https://support.google.com/youtube/answer/12220281>. Les relectures
  comptent dans le pourcentage moyen vu, qui dépasse donc 100 % sur une
  boucle. **Aucun seuil officiel** publié ; les « 70 % c'est bien » des
  blogs sont du consensus non sourcé.
- **Instagram** : courbe de **rétention** par Reel (août 2025) et **taux de
  saut** = part des vues où le Reel est passé dans les 3 premières
  secondes, qui remplace le « view rate » ; aussi exposé par l'API (Meta for
  Developers, 3 déc. 2025,
  <https://developers.facebook.com/blog/post/2025/12/03/instragram-api-updates/>).
  Instagram : « la courbe descend toujours, mais plus elle est plate, plus
  l'audience est engagée » (cité par Social Media Today,
  <https://www.socialmediatoday.com/news/instagram-adds-retention-insights-reels/758464/>).
  Aucun seuil officiel.
- **TikTok** : temps moyen vu, « a regardé la vidéo en entier », courbe de
  rétention par seconde dans TikTok Studio ; définitions trouvées seulement
  chez des tiers. Pas de seuil officiel.
- **Comportement réel** : données données par 347 utilisateurs TikTok
  (9,2 M recommandations) ; la plupart finissent 30 à 50 % des vidéos, et
  davantage celles de comptes qu'ils ne suivent pas (Zannettou et al., CHI
  2024, <https://arxiv.org/abs/2301.04945>). Preuve **moyenne** (panel non
  représentatif). Kuaishou compte une lecture « valide » au-delà de 7 s
  (rapporté par un blog d'analyse de KuaiRand ; **faible**).

### 4.2 Ce que Svarog devrait faire

1. **Ne jamais comparer des % moyens vus bruts entre durées.** Calculer un
   **% vu relatif** : résidu de `logit(min(%vu, 0,99))` sur `ln(durée)`,
   ajusté par régression robuste sur les posts du créateur rétrécie vers
   une courbe par réseau (D2Q simplifié : à défaut d'assez de posts, rang du
   % vu dans la tranche de durée du créateur, tranches à frontières 10, 20,
   35, 60, 120 s). Plafonner à 99 % avant le logit pour gérer les boucles,
   et garder le taux de relecture (%vu − 100 % quand positif) comme
   signal séparé.
2. **Rétention à 3 s** = 1 − taux de saut (Instagram), « a choisi de
   regarder » (Shorts), ou point à 3 s de la courbe TikTok. C'est la mesure
   directe de l'accroche : la relier aux traits des 3 premières secondes que
   Svarog connaît (texte, parole, visage, mouvement, première coupe). C'est
   là que Svarog a un avantage unique.
3. **Analyse de courbe** (quand la courbe par seconde est importée) :
   - convertir la courbe en **taux de départ par seconde** (hasard discret
     `h(s) = 1 − R(s+1)/R(s)`) ;
   - le comparer à la courbe **typique du créateur à durée comparable**
     (médiane des 10 dernières vidéos de même tranche, comme YouTube) ;
   - repérer les **pics de départ** : seconde où `h(s)` dépasse 2× le
     hasard typique et au moins 3 points de % ;
   - **étude d'événements sur le montage** : agréger sur tous les posts le
     hasard dans la seconde qui suit chaque type d'événement du montage
     (coupe, transition, changement de musique, fin de phrase, silence > 0,7
     s, apparition de texte) contre le hasard de base à la même position
     relative. Résultat : « chez toi, les silences de plus de 0,7 s
     précèdent 1,6× plus de départs ». Aucun outil grand public ne peut
     faire ce lien ; Svarog a la timeline.
4. **Pas de seuils absolus affichés comme officiels.** Afficher le rang du
   post dans l'historique du créateur (« meilleure rétention à 3 s sur tes
   40 derniers Reels de moins de 30 s »).

---

## 5. Expérimentation

### 5.1 Ce qu'on sait

- **Trial Reels** (Instagram, déc. 2024 ; ouvert plus largement en juillet
  2025) : le Reel est d'abord montré à des non-abonnés ; métriques au bout
  d'environ 24 h ; partage automatique possible s'il marche dans les 72 h.
  Sources primaires :
  <https://creators.instagram.com/blog/instagram-trial-reels>,
  <https://about.fb.com/news/2024/12/trial-reels-try-content-non-followers/>.
  C'est le meilleur outil d'A/B disponible : deux variantes testées sur des
  publics comparables, sans fatiguer les abonnés.
- **YouTube « Test & Compare »** : jusqu'à 3 titres et/ou miniatures ; le
  gagnant est choisi sur la **part de temps de visionnage**, pas le taux de
  clics, avec un verdict « Gagnant » (significatif) ou « Préféré ». Source
  primaire : <https://support.google.com/youtube/answer/16391400>. Pensé
  pour le format long ; pour les Shorts, je n'ai pas trouvé de confirmation
  officielle.
- **Thompson sampling** (Russo et al., tutoriel,
  <https://arxiv.org/abs/1707.02038>) : tirer une valeur dans la loi a
  posteriori de chaque option et jouer la meilleure ; bon compromis
  exploration/exploitation. Pour **identifier** la meilleure option plutôt
  que maximiser le gain, la variante « top-two » (Russo 2016,
  <https://arxiv.org/abs/1602.08448>) est plus adaptée. Preuve **forte**.
- **Expériences sur une seule série temporelle** : randomiser dans le temps
  et tester par permutation exacte (Bojinov et Shephard, JASA 2019,
  <https://shephard.scholars.harvard.edu/resource/cause20170718pdf> ; plans « switchback »
  optimaux : <https://arxiv.org/abs/2009.00148>). Équivalent médical : les
  essais N-of-1 (guide AHRQ, Kravitz et Duan 2014,
  <https://effectivehealthcare.ahrq.gov/products/n-1-trials/research-2014-5>).
  Preuve **forte**. C'est la forme honnête d'un A/B pour un créateur seul.
- **Réduction de variance** par covariable pré-traitement (CUPED, voir
  1.5) : la médiane du compte et les vues à 1 h sont d'excellentes
  covariables.

### 5.2 Le problème de la puissance, chiffré

L'écart type de `ln(performance relative)` est typiquement proche de 1 sur
les réseaux courts (à mesurer sur les données de chaque créateur). Pour
détecter un effet de +30 % (`δ = ln 1,3 = 0,26`) à 5 %/80 % :
`n par bras ≈ 2 × (1,96 + 0,84)² × σ² / δ² ≈ 230`. Même si une covariable
réduit σ à 0,6, il faut ~80 posts par bras. **Un post A contre un post B
ne prouve rien**, et le moteur doit le dire.

### 5.3 Ce que Svarog devrait faire

1. **Calculateur d'effet détectable** : à partir du σ résiduel du créateur,
   afficher « avec 10 posts de chaque côté, tu ne verras qu'un écart d'au
   moins ×1,9 ». Cela cadre les attentes avant tout test.
2. **Plan d'essai proposé** : pour une question (« sous-titres ou non ? »),
   Svarog tire l'assignation de chaque prochaine vidéo par blocs équilibrés
   (ABBA sur 4 posts, puis répéter), avec un générateur semé par le
   nom de l'essai : déterministe, mais indépendant des envies du créateur —
   c'est ce qui casse la confusion (le créateur ne garde pas « la bonne
   idée » pour le bon jour). Analyse : différence des moyennes de `y` avec
   ajustement CUPED, **test de permutation exact** sur les assignations
   possibles, et lecture bayésienne avec a priori rétréci.
3. **Trial Reels comme bras** : quand le créateur a Instagram, proposer de
   publier les deux variantes en Trial Reels le même jour à la même heure ;
   comparer vues, taux de saut et envois par portée à 24 h. Un essai, deux
   variantes, un public de non-abonnés : de loin le meilleur rapport signal
   sur bruit disponible.
4. **« Quoi essayer ensuite »** : bandit top-two Thompson sur les niveaux
   d'un facteur, avec la loi a posteriori du modèle §1 (normale sur l'effet
   log). Tirage déterministe semé par la date de l'analyse. Ne proposer
   qu'**un** essai à la fois, et préférer le facteur à plus forte
   **valeur d'information** (variance a posteriori × écart plausible) :
   « on ne sait pas encore si tes vidéos de plus de 45 s marchent ;
   essaie-en 4 ».
5. **Règle d'arrêt annoncée d'avance** : un essai s'arrête au nombre de
   posts fixé ou quand `P(A > B) ≥ 0,95` ou `≤ 0,05` à un des contrôles
   prévus (tous les 4 posts) ; pas de coup d'œil libre qui gonfle les faux
   positifs.

---

## 6. Ruptures et fatigue

### 6.1 Ce qu'on sait

- **BOCPD** (Adams et MacKay, 2007, <https://arxiv.org/abs/0710.3742>) :
  détection bayésienne en ligne de la rupture la plus récente par
  « longueur de série » ; récursion simple, exacte avec un modèle conjugué
  (Normale-Gamma). Implémentation Rust existante (crate `changepoint`,
  <https://docs.rs/changepoint/>, licence à vérifier). Preuve **forte**.
- **CUSUM** (Page, 1954, <https://doi.org/10.1093/biomet/41.1-2.100>) :
  somme cumulée des écarts au-dessus d'une marge `k`, alerte au-delà de `h`.
  Le plus simple, très étudié. Preuve **forte**.
- **PELT** (Killick et al., JASA 2012, <https://arxiv.org/abs/1101.1438>) :
  segmentation hors ligne optimale en temps linéaire. Preuve **forte**.
- **Fatigue des spectateurs** : sur Kuaishou (dizaines de millions
  d'utilisateurs), l'intérêt baisse après une série de contenus très
  semblables à ceux vus récemment ; le modéliser améliore la recommandation
  (FRec, SIGIR 2024, <https://arxiv.org/abs/2405.11764>). Preuve **moyenne**
  côté spectateur ; aucune étude trouvée sur l'usure d'un *format* d'un
  créateur. La saturation publicitaire (« wear-out ») est un consensus ancien
  du marketing, mais hors de ce périmètre.
- **Fréquence de publication** : aucune étude causale trouvée sur la
  cannibalisation ; les études vidIQ (corrélationnelles, auteurs le disent)
  ne tranchent pas. Consensus non sourcé.

### 6.2 Ce que Svarog devrait faire

1. **Changement de régime du compte** : BOCPD sur la série des
   `ln(vues à J+7)` du compte (pas sur la performance relative, qui
   s'adapte à la rupture et la masquerait). Modèle Normale-Gamma, hasard
   constant 1/40 posts, alerte si `P(rupture dans les 5 derniers posts) ≥
   0,7`. Message : « depuis le 12 novembre, tes vues ont changé de niveau
   (×0,45) ». Alors : recentrer la référence (médiane seulement sur les
   posts après la rupture) et ne pas mélanger les deux régimes dans les
   effets de §1 (ajouter l'indicatrice de régime).
2. **Contrôle léger en complément** : CUSUM bilatéral sur les résidus
   standardisés du modèle §1, `k = 0,5`, `h = 5` (fausse alerte moyenne de
   l'ordre de plusieurs centaines de posts en loi normale). Bon pour
   « quelque chose cloche depuis 6 posts ».
3. **Rapport rétrospectif** : PELT avec pénalité BIC pour découper
   l'historique en périodes et les montrer sur la frise.
4. **Usure d'un format** : ajouter au modèle, pour le format, l'accroche et
   la série, la variable « **rang d'usage** » = `ln(1 + nombre de posts du
   même niveau dans les 30 jours précédents)`, coefficient rétréci. Un
   coefficient négatif avec `P < 0` ≥ 0,9 → « ton format « Avant/Après »
   rapporte moins à chaque nouvelle répétition rapprochée ». Ajouter aussi
   `ln(jours depuis le dernier post du même format)` (effet nouveauté).
5. **Garde-fou majeur : régression vers la moyenne.** Un format est souvent
   adopté *après* un succès ; ses posts suivants retombent mécaniquement.
   Exclure du calcul d'usure le post qui a lancé le format, et ne conclure
   qu'après ≥ 6 répétitions.

---

## 7. Mises à jour des plateformes 2025-2026

| Plateforme | Changement | Source | Force | Pour Svarog |
|---|---|---|---|---|
| Instagram | Mosseri (janv. 2025) : trois chiffres à suivre — temps moyen vu, « j'aime » par portée, **envois par portée** ; le taux compte plus que le total ; les envois comptent plus pour toucher les non-abonnés | Rapporté par Social Media Today, <https://www.socialmediatoday.com/news/instagram-shares-algorithm-insights-for-2025/738034/> (vidéo primaire non revue) | moyenne | Ratios par vue ou par portée, jamais des comptes bruts. Envois = partages Buffer ÷ vues |
| Instagram | Courbe de rétention par Reel ; **taux de saut** à 3 s remplace le « view rate » (août 2025) ; taux de saut et republications dans l'API (déc. 2025) | <https://developers.facebook.com/blog/post/2025/12/03/instragram-api-updates/> | forte | Importer le taux de saut : mesure directe de l'accroche (§4) |
| Instagram | **Trial Reels** (déc. 2024, élargi juillet 2025) | <https://creators.instagram.com/blog/instagram-trial-reels> | forte | Bras d'essai A/B (§5) |
| Instagram | « Your Algorithm » : l'utilisateur voit et édite les sujets de ses recommandations (déc. 2025, étendu au fil et à Explorer en juin 2026) | <https://about.instagram.com/blog/announcements/reels-algorithm-control> | forte | Le **sujet** explicite pèse davantage : garder l'étiquette « sujet » dans le modèle |
| YouTube Shorts | Depuis le 31 mars 2025, une vue = chaque lancement ou relance, sans durée minimale ; l'ancienne mesure devient « **engaged views** », base de la monétisation | TechCrunch, <https://techcrunch.com/2025/03/26/youtube-is-changing-how-youtube-shorts-views-are-counted> | forte (annonce reprise partout) | **Rupture de série** au 31/03/2025 : ne pas comparer les vues avant/après ; préférer les engaged views à l'import, ou ajouter l'indicatrice de période |
| YouTube Shorts | Shorts jusqu'à 3 min depuis le 15 oct. 2024 | <https://blog.youtube/news-and-events/tall-updates-coming-to-shorts/>, <https://support.google.com/youtube/answer/15424877> | forte | Durée en tranches jusqu'à 180 s |
| YouTube | « Viewed vs. swiped away » ; rétention typique sur les 10 dernières vidéos de durée similaire | <https://support.google.com/youtube/answer/12220281>, <https://support.google.com/youtube/answer/9314415> | forte | §4 |
| YouTube | Test & Compare : 3 titres/miniatures, gagnant à la part de temps vu | <https://support.google.com/youtube/answer/16391400> | forte | §5 |
| TikTok | Recommandation : interactions, informations de la vidéo, réglages ; abonnés et succès passés pas des facteurs directs | <https://newsroom.tiktok.com/en-us/how-tiktok-recommends-videos-for-you/> | forte (mais ancien, 2020) | Justifie la référence « au compte » plutôt qu'aux abonnés |
| TikTok | Creator Search Insights (mars 2024) : sujets recherchés, filtre « content gap » ; valeur de recherche intégrée au Creator Rewards Program | <https://newsroom.tiktok.com/creator-search-insights> | forte | Facteur « mot-clé dit dans les 3 premières s et écrit dans la légende » ; pas d'API, saisie manuelle possible |
| X | 2023 : poids publiés — réponse 13,5, réponse à laquelle l'auteur répond 75, retweet 1, j'aime 0,5, signalement −369 | <https://github.com/twitter/the-algorithm-ml/blob/main/projects/home/recap/README.md> | forte, mais **périmée** | Historique seulement |
| X | 2026 : nouveau code « For You » (modèle Phoenix, score = somme pondérée de probabilités prédites). Poids par défaut rapportés (sept. 2026) : partage par copie de lien 20, réponse 5, citation 5, envoi en message 5, abonnement à l'auteur 4, retweet 1, j'aime 0,5, signalement −234, masquer l'auteur −58,8 | Dépôt <https://github.com/xai-org/x-algorithm> (poids dans `home-mixer/params/param.rs`, **valeurs lues via** <https://ppc.land/x-gives-copy-link-shares-a-feed-weight-of-20-against-0-5-for-likes/>) | moyenne (dépôt primaire, chiffres non relus moi-même ; X précise que les poids mêlent valeur et rareté, et que la production peut différer) | Pour X : rapporter réponses et partages par vue, pas les j'aime. Ne jamais présenter ces poids comme des « points » |
| LinkedIn | Temps moyen vu ajouté aux statistiques vidéo (2025) ; une vue = plus de 2 s | Digiday, <https://digiday.com/media/why-linkedin-is-spotlighting-the-average-watch-time-metric-to-support-its-video-push/> | faible à moyenne | Importer le temps moyen vu ; peu de sources primaires sur le classement |

---

## 8. Rapporter honnêtement

### 8.1 Ce qu'on sait

- **Les fourchettes chiffrées ne détruisent pas la confiance.** Cinq
  expériences (5 780 personnes, dont un essai sur le site de BBC News) : un
  chiffre présenté avec sa fourchette (« 3,9 %, entre 3,7 et 4,1 ») est
  perçu comme incertain sans perte notable de confiance ; un avertissement
  verbal vague, lui, la fait baisser (van der Bles et al., PNAS 2020,
  <https://pmc.ncbi.nlm.nih.gov/articles/PMC7149229>). Preuve **forte**.
- **Les intervalles de confiance trompent sur la taille de l'effet.**
  Montrer un intervalle de confiance de la moyenne (plutôt que la dispersion
  des résultats individuels) fait surestimer l'effet et la somme qu'on est
  prêt à payer (Hofman, Goldstein et Hullman, CHI 2020,
  <https://doi.org/10.1145/3313831.3376454>). Preuve **forte**. Pour un
  créateur, la question est « que va faire *mon prochain post* ? », donc un
  **intervalle de prédiction**.
- **Fréquences naturelles** : « 7 posts sur 10 » se comprend mieux que
  « 70 % » (Gigerenzer et Hoffrage, 1995,
  <https://doi.org/10.1037/0033-295X.102.4.684>). Preuve **forte**.
- **Graphiques de résultats hypothétiques** (HOPs) : animer des tirages
  plausibles améliore la lecture de l'incertitude (Hullman, Resnick et Adar,
  PLOS ONE 2015, <https://doi.org/10.1371/journal.pone.0142444>). Preuve
  **moyenne**.
- **Langage calibré** : le GIEC associe des mots fixes à des probabilités
  (« probable » ≥ 66 %, « très probable » ≥ 90 %) ; guide :
  <https://www.ipcc.ch/site/assets/uploads/2017/08/AR5_Uncertainty_Guidance_Note.pdf>.
  Preuve **moyenne** (convention, efficacité discutée), mais au moins
  cohérente.

### 8.2 Ce que Svarog devrait faire

1. **Trois niveaux de mots, fixés à des seuils**, jamais improvisés :
   - « **piste** » : `0,75 ≤ P(effet > 1) < 0,9` — montré dans le rapport,
     jamais en suggestion ;
   - « **probable** » : `0,9 ≤ P < 0,97` ;
   - « **solide** » : `P ≥ 0,97` et stable dans ≥ 80 % des sous-
     échantillons et sur ≥ 2 fenêtres de temps.
2. **Phrase type** : « Tes vidéos avec sous-titres font **en général ×1,3**
   (entre ×1,1 et ×1,6) les vues habituelles du compte, à durée, heure et
   format égaux. **Probable**, sur 38 posts contre 21. » Le « à … égaux »
   dit ce qui a été contrôlé ; le reste du langage dit « va avec », jamais
   « fait ».
3. **Un intervalle de prédiction à côté** : « mais un post seul varie
   beaucoup : 8 fois sur 10, entre ×0,4 et ×3 ». Cela empêche de lire un
   effet moyen comme une promesse.
4. **Montrer les effectifs et le nombre de tests** partout, et afficher
   **l'effet rétréci**, pas l'écart brut (l'écart brut gonfle, §1.1).
5. **Afficher ce qu'on ne sait pas** : liste « pas assez de données pour
   juger » (facteurs avec intervalle qui englobe ×1 et peu de posts),
   alimentant la suggestion d'essai (§5).
6. **Visuel** : barre horizontale centrée sur ×1, échelle log, point pour
   l'estimation rétrécie, trait épais 80 %, trait fin 95 % ; jamais de barre
   pleine partant de zéro (elle suggère une certitude). Optionnel : HOPs
   sur l'histogramme des prochains posts plausibles.
7. **Annoncer les ruptures de mesure** (Shorts mars 2025, changement de
   régime détecté) dans le texte de l'écran, pas seulement dans une note.

---

## Recommandations pour le moteur

Classées par **gain** puis **difficulté** (D1 facile → D3 lourd). Toutes en
Rust pur et déterministes.

| # | Recommandation | Gain | Diff. | Source principale |
|---|---|---|---|---|
| 1 | **Modèle multivarié ridge par groupes** sur `ln(performance relative)`, pénalités choisies par LOO en forme fermée ; suggestions seulement depuis ce modèle | très fort : retire la confusion entre facteurs et le gonflement des gagnants | D2 | Efron-Morris 1975 ; Gelman-Hill-Yajima 2012 |
| 2 | **BH à q = 0,10** sur tous les tests univariés effectués, tests hiérarchiques par découpage, afficher le nombre de tests | fort | D1 | Benjamini-Hochberg 1995 |
| 3 | **Comparer à âge égal** (vues à J+7 interpolées en log) et exclure ou prévoir les posts < 72 h | fort : retire un biais contre tout ce qui est récent | D1 | Szabo-Huberman 2010 |
| 4 | **Rapport honnête** : effet rétréci + intervalle 80/95 + intervalle de prédiction en fréquences naturelles + vocabulaire piste/probable/solide fixé | fort (confiance et décisions) | D1 | van der Bles 2020 ; Hofman et al. 2020 |
| 5 | **Prévision précoce Szabo-Huberman à deux points**, rétrécie compte → réseau, intervalles conformes, centile de trajectoire et alerte « démarre fort » | fort, visible tout de suite | D2 | Szabo-Huberman ; Cheng et al. 2014 ; Angelopoulos-Bates |
| 6 | **% vu relatif à la durée** et rétention à 3 s, dès l'import des CSV | fort, condition de toute analyse de rétention | D1 | Wu-Rizoiu-Xie 2018 ; aide YouTube 9314415 |
| 7 | **Étude d'événements courbe × timeline** : hasard de départ après coupes, silences, textes, changements de musique | très fort et unique à Svarog | D3 (attend les courbes par seconde) | méthode dérivée de Wu et al. et D2Q ; pas d'étude publiée — à valider sur données |
| 8 | **Pooling partiel compte/réseau/niche** (ridge sur matrice élargie, τ a priori demi-normale 0,3) | fort pour 2 à 5 comptes | D2 | Gelman 2006 |
| 9 | **Rupture de régime** BOCPD sur `ln(vues J+7)` + CUSUM sur résidus ; recentrage de la référence après rupture ; indicatrice de mesure Shorts 31/03/2025 | moyen à fort | D2 | Adams-MacKay 2007 ; Page 1954 ; annonce YouTube mars 2025 |
| 10 | **Essais honnêtes** : calculateur d'effet détectable, plans ABBA semés, test de permutation + CUPED, Trial Reels comme bras, top-two Thompson pour « quoi essayer » | moyen à fort (change le comportement du créateur) | D2 | Bojinov-Shephard 2019 ; Russo 2016 ; Trial Reels |
| 11 | **Non-linéarité du rythme et de la durée** (tranches ou quadratique rétréci) ; traits « visage/plan serré/texte/parole dans la 1re s » | moyen | D1 | MSV arXiv 2604.19995 ; Ling et al. 2022 |
| 12 | **Usure de format** par « rang d'usage » et nouveauté, avec garde-fou régression vers la moyenne | moyen | D1 | FRec SIGIR 2024 (indirect) |
| 13 | **Effet de période** (mois) rétréci contre la dérive d'algorithme | moyen | D1 | principe hiérarchique ; changements 2025-2026 du §7 |
| 14 | **Interactions pré-déclarées seulement**, pénalité ×4, seuils d'effectif | faible à moyen | D1 | principe de hiérarchie |
| 15 | **Hawkes / HIP** pour la prévision, seulement si un backtest bat Szabo-Huberman de 10 % | incertain | D3 | Rizoiu et al. 2017 ; SEISMIC 2015 |

### Ce qu'il ne faut pas faire

- Un « score de viralité » depuis le contenu seul (Martin et al. 2016 ;
  Xu et Wang 2026).
- Des seuils de rétention présentés comme officiels : aucune plateforme
  n'en publie.
- Des poids d'algorithme (X) présentés comme des points : ce sont des
  multiplicateurs de probabilités, qui changent sans préavis.
- Un verdict sur un seul A contre un seul B.

### Limites de cette recherche

- Pas d'étude causale publique sur l'effet des traits de montage (rythme,
  accroche visuelle, sous-titres) sur les vues entre niches : c'est une
  lacune de la littérature, pas seulement de cette synthèse.
- Plusieurs déclarations de plateformes ne sont connues que par la presse
  spécialisée (Mosseri janv. 2025, chiffres du dépôt X de 2026) ; elles
  sont marquées comme telles.
- Les ordres de grandeur de σ (§5.2) sont à mesurer sur les données réelles
  de chaque créateur avant d'être affichés.
