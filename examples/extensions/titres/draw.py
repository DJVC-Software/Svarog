"""Ce que les quatre titres partagent : couleurs, mouvements, police,
placement, et l'horloge qui dit où en est l'entrée et la sortie.

Les tailles se comptent en fraction de la hauteur de l'image : le même
réglage rend pareil en 1080p comme en vignette.
"""

import math

import cairo


def rgba(text, fade=1.0):
    """`#rrggbbaa`, la seule écriture qu'envoie Svarog, en quatre canaux ;
    `fade` multiplie l'opacité."""
    digits = str(text).lstrip("#")
    if len(digits) == 6:
        digits += "ff"
    try:
        red, green, blue, alpha = (int(digits[i : i + 2], 16) / 255 for i in range(0, 8, 2))
    except ValueError:
        red, green, blue, alpha = 1.0, 1.0, 1.0, 1.0
    return red, green, blue, alpha * fade


def number(values, name, fallback):
    try:
        return float(values.get(name, fallback))
    except (TypeError, ValueError):
        return float(fallback)


def clamp(t):
    return min(max(t, 0.0), 1.0)


def ease(t):
    """Départ et arrivée doux : un mouvement qui ne claque pas."""
    t = clamp(t)
    return t * t * (3 - 2 * t)


def ease_out(t):
    """Vite puis lent : un compteur qui freine en arrivant."""
    return 1 - (1 - clamp(t)) ** 3


def overshoot(t):
    """Dépasse un peu puis revient : ce qui « saute » à l'écran."""
    t = clamp(t)
    back = 1.70158
    return 1 + (back + 1) * (t - 1) ** 3 + back * (t - 1) ** 2


def window(t, start, end):
    """La progression de `t` entre `start` et `end`, bornée à 0..1."""
    if end <= start:
        return 1.0 if t >= end else 0.0
    return clamp((t - start) / (end - start))


class Clock:
    """L'instant d'une image, et où en sont l'entrée et la sortie.

    `entry` et `exit` sont des secondes, réglées dans l'inspecteur. Si
    elles ne tiennent pas dans la durée du média, elles rétrécissent
    ensemble : un titre court entre et sort quand même.
    """

    def __init__(self, now, total, values):
        self.now, self.total = now, max(total, 1e-6)
        entry = max(number(values, "entry", 0.8), 0.0)
        exit_ = max(number(values, "exit", 0.6), 0.0)
        room = self.total * 0.9
        if entry + exit_ > room:
            shrink = room / (entry + exit_)
            entry, exit_ = entry * shrink, exit_ * shrink
        self.entry, self.exit = entry, exit_

    def entering(self):
        """De 0 à 1 pendant l'entrée, puis 1."""
        return window(self.now, 0.0, self.entry)

    def leaving(self):
        """0, puis de 0 à 1 pendant la sortie, qui finit avec le média."""
        return window(self.now, self.total - self.exit, self.total)

    def since(self, seconds):
        """Les secondes passées depuis `seconds`, jamais négatives."""
        return max(self.now - seconds, 0.0)


def clear(context, width, height):
    context.set_operator(cairo.OPERATOR_CLEAR)
    context.rectangle(0, 0, width, height)
    context.fill()
    context.set_operator(cairo.OPERATOR_OVER)


def face(context, values, size, bold=None):
    """La police réglée, que fontconfig résout : une famille absente
    retombe sur la plus proche, jamais sur une erreur."""
    family = str(values.get("font") or "Sans").strip() or "Sans"
    heavy = values.get("bold", True) if bold is None else bold
    weight = cairo.FONT_WEIGHT_BOLD if heavy else cairo.FONT_WEIGHT_NORMAL
    context.select_font_face(family, cairo.FONT_SLANT_NORMAL, weight)
    context.set_font_size(max(size, 1.0))


def measure(context, words):
    """Largeur d'avance et hauteur d'encre d'un texte dans la police posée."""
    extents = context.text_extents(words)
    return extents.x_advance, extents.height


def write(context, words, x, baseline, color):
    """Un texte dont l'avance commence en `x`. Un texte laisse un point
    courant : sans chemin neuf, la forme suivante y serait reliée."""
    context.new_path()
    context.move_to(x, baseline)
    context.set_source_rgba(*color)
    context.show_text(words)
    context.new_path()


def rounded(context, x, y, width, height, radius):
    radius = max(min(radius, width / 2, height / 2), 0.0)
    context.new_path()
    context.arc(x + width - radius, y + radius, radius, -math.pi / 2, 0)
    context.arc(x + width - radius, y + height - radius, radius, 0, math.pi / 2)
    context.arc(x + radius, y + height - radius, radius, math.pi / 2, math.pi)
    context.arc(x + radius, y + radius, radius, math.pi, 3 * math.pi / 2)
    context.close_path()


def place(position, frame, box):
    """Le coin haut gauche d'une boîte `box` (largeur, hauteur) dans
    l'image `frame`, à la position nommée, dans la zone sûre des titres."""
    (width, height), (box_w, box_h) = frame, box
    margin_x, margin_y = width * 0.06, height * 0.08
    words = str(position).split()
    x = (width - box_w) / 2
    if "gauche" in words:
        x = margin_x
    elif "droite" in words:
        x = width - margin_x - box_w
    y = (height - box_h) / 2
    if "haut" in words:
        y = margin_y
    elif "bas" in words:
        y = height - margin_y - box_h
    return x, y


def fit(context, values, words, size, room):
    """La taille de police qui fait tenir `words` dans `room` pixels."""
    face(context, values, size)
    advance, _ = measure(context, words)
    if advance > room > 0:
        size *= room / advance
        face(context, values, size)
    return size
