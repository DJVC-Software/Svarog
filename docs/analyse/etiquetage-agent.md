# Faire étiqueter les posts par l'agent (SV-438)

La voie intelligente de l'étiquetage, sans moteur d'IA dans Svarog : la
fenêtre écrit un lot compact, l'agent (Claude Code ou tout autre) le lit et
écrit un fichier d'étiquettes, la fenêtre le relit et le valide contre le
catalogue (`catalogue.md`).

## Le geste

Dans Diffusion › Analyse, carte « Étiquettes » :

1. **Faire étiqueter par l'agent** écrit le lot dans le dossier de
   l'analyse du cache (`~/.cache/svarog/analyse/lot-etiquettes.md` sous
   Linux) et dit son chemin. On le donne à l'agent : « lis ce fichier et
   fais ce qu'il demande ».
2. L'agent écrit `etiquettes.json` dans le même dossier.
3. **Relire les étiquettes de l'agent** le lit : les étiquettes valides
   sont gardées, source « par l'agent » ; chaque refus est dit.

Une étiquette posée à la main l'emporte toujours ; une relecture remplace
les étiquettes de l'agent des posts qu'elle cite, et laisse les autres.

## Le lot (`lot-etiquettes.md`)

Écrit pour coûter peu de tokens : la consigne et la forme de la réponse,
les identifiants permis axe par axe (`id (nom)`), puis chaque post :

```markdown
### p-42
tiktok · niche food · le 15/01 à 09:00
Texte : Arrête de rater tes pâtes ! #cuisine
Ouverture : Arrête de faire ça
```

- la clé du post (identifiant Buffer, ou `compte@instant` pour un post
  d'avant la fiche) ;
- le réseau, la niche du compte, la date à Paris ;
- le texte sur une ligne, 300 caractères au plus ;
- l'ouverture : titres et sous-titres des trois premières secondes, pour
  un post publié depuis Svarog.

Seuls les posts sans étiquette de l'agent ni de la main y entrent, 200 au
plus, les plus récents d'abord.

## Le fichier d'étiquettes (`etiquettes.json`)

```json
{
  "version": 1,
  "labels": [
    { "post": "p-42", "hook": "stop-doing", "format": "tutorial",
      "tone": "educational", "cta": "comment",
      "structure": "problem-solution", "topic": "quick-recipe" }
  ]
}
```

- `version` vaut 1 ; une autre version refuse le fichier entier.
- `post` est une clé du lot ; un post inconnu est refusé.
- Chaque axe (`hook`, `format`, `tone`, `cta`, `structure`, `topic`) est
  facultatif. Un identifiant hors du catalogue est refusé et dit ; les
  autres axes du même post restent.
- Une accroche peut être une accroche commune ou celle d'une niche ; un
  sujet est celui d'une niche.
