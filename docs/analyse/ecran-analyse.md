# L'écran Analyse et le rapport pour l'agent (SV-437)

La vue **Analyse** de Diffusion montre ce que le moteur (`moteur.md`) dit
des posts des comptes Buffer, de haut en bas :

1. **Ce qui marche maintenant** : au plus cinq lignes, ce qui monte ou
   baisse sur 14 jours contre les 60 d'avant puis les constats les plus
   forts, ce qui marche d'abord. En tête, « N écarts testés, k retenus »
   (SV-457). Chaque ligne dit son effet en « × », son mot (« probable »,
   « solide »), une barre centrée sur ×1 en échelle log (trait épais à
   80 %, fin à 95 %, point pour l'effet, le survol dit les bornes), son
   découpage (réseau, niche) et ses effectifs, en « va avec ».
2. **À essayer** : les suggestions tirées des constats retenus, chacune
   avec ce qu'un post seul fait 8 fois sur 10, puis trois
   **idées du catalogue** jamais essayées : les accroches des niches des
   comptes, puis les accroches générales, qu'aucun post n'a encore. Une
   idée n'est pas un constat : c'est dit.
3. **Meilleurs créneaux** : la grille jour × tranche de 3 h, tous réseaux
   ou un réseau, teintée par la performance relative médiane, le nombre
   de posts dans chaque case ; une case de moins de 5 posts est en retrait.
   Le survol dit la case.
4. **Posts** : le tableau, filtrable par réseau, compte, série et période
   (7, 30, 90 jours ou tout), triable par date, ×, vues ou engagement ; le
   × se lit sur les vues à J+7, « ≈ » quand elles sont prolongées, « trop
   récent » avant 72 h. Un
   clic sur le texte d'un post ouvre son **détail** : sa place face à la
   médiane de son compte, ses hashtags, le lien vers le post, le projet
   Svarog et ce que contient la vidéo, la courbe de ses vues relevées
   depuis la publication (et ses vues à +1 h, +24 h, +7 j), et ses
   étiquettes, chacune avec sa source, que la main corrige.
   Le détail dit aussi ses **statistiques du réseau** importées (SV-440),
   et ce que son réseau ne donne pas.
5. **Statistiques des réseaux** (SV-440, `exports-reseaux.md`) : glisser
   un export CSV de YouTube Studio, TikTok ou Instagram, ou « Importer un
   export… » ; ce que le fichier a donné, ses lignes sans post listées, et
   pour chaque réseau des comptes le nombre de posts qui ont des
   statistiques détaillées, ou qu'il n'en donne pas.
6. **Niche des comptes** et **Étiquettes** (SV-438).

Les états sans constat sont dits : relève en cours, pas de relève, pas de
post sur 90 jours, et « pas assez de données » avec le compte des posts
comparables et ce qu'il faut pour un constat. L'écran dit aussi que Buffer
ne donne pas les tendances extérieures (sons, sujets du moment) : rien
n'est inventé.

L'analyse se refait seulement quand les posts, leurs étiquettes, leurs
liens ou le catalogue changent.

## Le rapport pour l'agent

Le bouton **Rapport pour l'agent** écrit `rapport-analyse.md` dans le
dossier `analyse` du cache de Svarog (à côté de `lot-etiquettes.md`).
Markdown compact, à donner tel quel à l'agent pour une lecture plus fine à
peu de tokens :

```markdown
# Analyse des posts

399 posts, dont 381 comparables à leur compte : ×1 = la médiane des vues à
J+7 des 20 posts précédents du compte … 312 écarts testés, 9 retenus par
Benjamini-Hochberg (q = 0,10) …

## Constats retenus

- Créneau : mardi 18–21 h — va avec ×3,2 les vues habituelles, 7 posts contre 166 · sur TikTok — solide (80 % : ×2,1 à ×4,8 ; 95 % : ×1,7 à ×5,9)

## Pistes (ne passent pas le contrôle des fausses découvertes)

- Format : Tuto — va avec ×1,4 les vues habituelles, 9 posts contre 40 — piste (80 % : ×1,1 à ×1,8 ; 95 % : ×0,9 à ×2,1)

## Maintenant (14 jours contre les 60 d'avant)

- Accroche : Interdiction — ×0,8 sur 14 jours (11 posts contre 50 avant)

## Suggestions

- Publie sur TikTok le mardi vers 19 h (8 fois sur 10, un post comme ça fait entre ×1,1 et ×5,2 de l'ordinaire)

## Les 20 meilleurs

- **×2,3** TikTok · le 13/12 à 22:00 · 25 017 vues · tt1-10 · engagement 7,1 %
  Pourquoi personne ne t'a jamais dit ça ? #astuce
  Vidéo : 21 s · 9 plans · 26 coupes/min · sous-titres · ouverture « … »

## Les 20 pires
…
```

Au plus 30 constats ; le texte d'un post est ramené à une ligne de 200
caractères ; la ligne « Vidéo » n'apparaît que pour un post publié depuis
Svarog dont le projet a été lu (SV-435). Aucune clé ni jeton n'y figure.
