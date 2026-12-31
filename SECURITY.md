# Politique de sécurité

## Versions prises en charge

Aucune version n'est publiée : le projet est en conception (jalon M0). Seule
`main` reçoit des correctifs. À partir de la première release, la dernière
version publiée les reçoit aussi ; les versions antérieures sont à mettre à
jour.

| Version | Correctifs de sécurité |
|---|---|
| `main` | oui |
| dernière version publiée | oui |
| versions antérieures | non |

## Signaler une vulnérabilité

Ne pas ouvrir d'issue publique.

Écrire à **contact@djvcorporation.com**, objet `[Svarog] sécurité`, avec :

- le commit ou la version concernée ;
- les étapes de reproduction : commande, outil MCP, fichier `.svarog` ;
- l'impact constaté.

Périmètre (`docs/INGENIERIE.md` § 7) : sortie des racines autorisées, injection
d'arguments vers ffmpeg, ffprobe ou whisper, fuite de secrets dans les journaux
ou les fichiers de projet, requête réseau hors des adaptateurs déclarés. Une
faille de ffmpeg ou d'une dépendance Rust se signale à son projet. Ce dépôt
suit les advisories RustSec de ses crates par `cargo deny` ; il ne suit pas
celles de ffmpeg, binaire fourni par le système et mis à jour avec lui.

## Délais de réponse

| Étape | Délai |
|---|---|
| Accusé de réception | 3 jours ouvrés |
| Qualification et plan de correction | 10 jours ouvrés |
| Correctif ou contournement publié | 90 jours au plus |

## Non-divulgation

- Le rapport reste confidentiel jusqu'à la publication du correctif, et au plus
  90 jours après le signalement.
- La publication cite le rapporteur, sauf demande contraire de sa part.
- Le projet ne divulgue pas l'identité du rapporteur sans son accord.
