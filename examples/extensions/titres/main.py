"""Titres animés : un paquet de générateurs de Svarog (SV-535).

Le contrat (docs/extensions/generateurs.md) : Svarog lance ce programme
une fois par génération, sans shell, depuis ce dossier. La demande arrive
en une ligne JSON sur l'entrée standard ; les images numérotées
(00001.png…), transparentes, vont dans `output_dir`, qui est vide ; chaque
ligne de la sortie standard est un objet JSON — `{"progress": 0.4}`
pendant, et `{"error": "…"}` avant de sortir en échec. Les traces vont sur
la sortie d'erreur, que Svarog garde dans le journal de l'extension.
"""

import json
import os
import sys
from fractions import Fraction

# Le protocole est en UTF-8 ; sous Windows, un tube serait sinon lu et
# écrit dans la page de code de la console (SV-539).
sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8")

CONTRACT = 1


def say(**message):
    print(json.dumps(message, ensure_ascii=False), flush=True)


def fail(reason):
    say(error=reason)
    sys.exit(2)


def load_cairo():
    """pycairo, ou l'échec qui dit comment l'installer."""
    try:
        import cairo
    except ImportError:
        fail(
            "pycairo manque : l'installer avec « pip install --user pycairo » "
            "ou le paquet python3-cairo de votre système"
        )
    return cairo


def fraction(asked, key, fallback):
    """Une fraction `"num/den"` de la demande, ou `fallback` si elle manque."""
    try:
        return Fraction(str(asked.get(key) or fallback))
    except (ValueError, ZeroDivisionError):
        fail(f"« {key} » illisible : {asked.get(key)!r}")


def frame_count(asked):
    frames = int(asked.get("frames") or 0)
    if frames < 1:
        fail("la demande ne dit pas combien d'images rendre")
    return frames


def main():
    try:
        asked = json.loads(sys.stdin.readline())
    except json.JSONDecodeError as error:
        fail(f"demande illisible : {error}")
    if asked.get("svarog_generator") != CONTRACT:
        fail(f"contrat {asked.get('svarog_generator')} inconnu, celui-ci parle le {CONTRACT}")
    cairo = load_cairo()
    import titles

    draw = titles.GENERATORS.get(asked.get("generator"))
    if draw is None:
        fail(f"générateur « {asked.get('generator')} » inconnu de cette extension")
    width, height = int(asked["width"]), int(asked["height"])
    frames = frame_count(asked)
    rate = fraction(asked, "frame_rate", "30")
    total = float(fraction(asked, "duration", Fraction(frames) / rate))
    values = asked.get("values") or {}
    out = asked["output_dir"]
    for index in range(frames):
        surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, width, height)
        context = cairo.Context(surface)
        # L'instant de l'image en secondes : les mouvements ont une durée à
        # eux, et un titre allongé tient plus longtemps sans entrer plus lentement.
        clock = titles.Clock(float(index / rate), total, values)
        draw(context, width, height, clock, values)
        surface.write_to_png(os.path.join(out, f"{index + 1:05d}.png"))
        say(progress=round((index + 1) / frames, 4))


if __name__ == "__main__":
    # Le dossier d'une extension est installé, pas un espace de travail :
    # rien n'y est écrit, pas même le cache des modules.
    sys.dont_write_bytecode = True
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    main()
