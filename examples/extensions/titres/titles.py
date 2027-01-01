"""Les quatre titres, par l'`id` que le manifeste leur donne.

Chaque générateur reçoit le contexte cairo d'une image, sa taille,
l'horloge de l'image (`draw.Clock`) et les valeurs que Svarog a jugées
contre le manifeste.
"""

from banner import banner
from call import call
from counter import counter
from draw import Clock
from opening import opening

GENERATORS = {"bandeau": banner, "ouverture": opening, "compteur": counter, "abonne": call}

__all__ = ["Clock", "GENERATORS"]
