"""Le dessin des trois graphes, une image à la fois.

Chaque générateur reçoit le contexte cairo d'une image, sa taille, son
instant `t` de 0 à 1, et les valeurs que Svarog a jugées contre le
manifeste. Les tailles se comptent en fraction de la hauteur : le même
réglage rend pareil en 1080p comme en vignette.
"""

import math

import cairo

FONT = "Sans"


def rgba(text):
    """`#rrggbbaa`, la seule écriture qu'envoie Svarog, en quatre canaux."""
    digits = text.lstrip("#")
    return tuple(int(digits[i : i + 2], 16) / 255 for i in range(0, 8, 2))


def numbers(text):
    found = []
    for part in str(text).split(","):
        part = part.strip().replace(" ", "")
        if part:
            try:
                found.append(float(part))
            except ValueError:
                continue
    return found


def ease(t):
    """Départ et arrivée doux : un mouvement qui ne claque pas."""
    t = min(max(t, 0.0), 1.0)
    return t * t * (3 - 2 * t)


def window(t, start, end):
    """La progression de `t` entre `start` et `end`, bornée à 0..1."""
    if end <= start:
        return 1.0 if t >= end else 0.0
    return min(max((t - start) / (end - start), 0.0), 1.0)


def clear(context, width, height, color):
    context.set_operator(cairo.OPERATOR_SOURCE)
    context.set_source_rgba(*rgba(color))
    context.rectangle(0, 0, width, height)
    context.fill()
    context.set_operator(cairo.OPERATOR_OVER)


def text(context, words, x, y, size, color, align="left"):
    context.select_font_face(FONT, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    context.set_font_size(size)
    extents = context.text_extents(words)
    shift = {"left": 0, "center": extents.width / 2, "right": extents.width}[align]
    context.move_to(x - shift - extents.x_bearing, y)
    context.set_source_rgba(*rgba(color))
    context.show_text(words)


def title(context, width, height, t, values):
    """Le titre, qui entre en fondu pendant le premier dixième."""
    shown = ease(window(t, 0.0, 0.1))
    red, green, blue, alpha = rgba(values.get("text_color", "#ffffffff"))
    context.select_font_face(FONT, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    context.set_font_size(height * 0.07)
    context.move_to(width * 0.08, height * 0.13)
    context.set_source_rgba(red, green, blue, alpha * shown)
    context.show_text(values.get("title", ""))


def curve(context, width, height, t, values):
    clear(context, width, height, values.get("background", "#00000000"))
    title(context, width, height, t, values)
    points = numbers(values.get("values", "")) or [0.0, 1.0]
    left, right = width * 0.1, width * 0.92
    top, bottom = height * 0.25, height * 0.85
    low, high = min(points), max(points)
    span = (high - low) or 1.0

    def at(index):
        x = left + (right - left) * index / max(len(points) - 1, 1)
        y = bottom - (bottom - top) * (points[index] - low) / span
        return x, y

    if values.get("grid", True):
        context.set_source_rgba(*rgba(values.get("text_color", "#ffffffff"))[:3], 0.18)
        context.set_line_width(max(height * 0.002, 1))
        for row in range(5):
            y = top + (bottom - top) * row / 4
            context.move_to(left, y)
            context.line_to(right, y)
        context.stroke()
    drawn = ease(window(t, 0.1, 0.9)) * (len(points) - 1)
    whole = int(drawn)
    context.set_source_rgba(*rgba(values.get("color", "#e4572eff")))
    context.set_line_width(float(values.get("line_width", 8)) * height / 1080)
    context.set_line_cap(cairo.LINE_CAP_ROUND)
    context.set_line_join(cairo.LINE_JOIN_ROUND)
    context.move_to(*at(0))
    for index in range(1, whole + 1):
        context.line_to(*at(index))
    tip = at(whole)
    if whole < len(points) - 1:
        (x0, y0), (x1, y1) = at(whole), at(whole + 1)
        part = drawn - whole
        tip = (x0 + (x1 - x0) * part, y0 + (y1 - y0) * part)
        context.line_to(*tip)
    context.stroke()
    context.new_path()
    context.arc(tip[0], tip[1], height * 0.012, 0, 2 * math.pi)
    context.fill()
    reached = points[min(whole + (1 if drawn > whole else 0), len(points) - 1)]
    label = f"{reached:g} {values.get('unit', '')}".strip()
    text(context, label, tip[0], tip[1] - height * 0.03, height * 0.045,
         values.get("text_color", "#ffffffff"), align="center")


def bars(context, width, height, t, values):
    clear(context, width, height, values.get("background", "#00000000"))
    title(context, width, height, t, values)
    amounts = numbers(values.get("values", "")) or [1.0]
    labels = [part.strip() for part in str(values.get("labels", "")).split(",")]
    count = len(amounts)
    high = max(max(amounts), 1e-9)
    left, right = width * 0.1, width * 0.9
    top, bottom = height * 0.25, height * 0.82
    slot = (right - left) / count
    color = values.get("color", "#3d8bfdff")
    ink = values.get("text_color", "#ffffffff")
    for index, amount in enumerate(amounts):
        # Chaque barre monte à son tour, les suivantes se chevauchant.
        start = 0.1 + 0.6 * index / count
        grown = ease(window(t, start, start + 0.35))
        bar = (bottom - top) * amount / high * grown
        x = left + slot * index + slot * 0.15
        context.set_source_rgba(*rgba(color))
        context.rectangle(x, bottom - bar, slot * 0.7, bar)
        context.fill()
        label = labels[index] if index < len(labels) else ""
        text(context, label, x + slot * 0.35, bottom + height * 0.06, height * 0.04, ink, "center")
        if values.get("show_values", True) and grown > 0:
            shown = f"{amount * grown:,.0f}".replace(",", " ")
            text(context, shown, x + slot * 0.35, bottom - bar - height * 0.02,
                 height * 0.04, ink, "center")


def parse_links(text_links, count):
    links = []
    for part in str(text_links).split(";"):
        part = part.strip()
        if ">" not in part:
            continue
        ends, _, label = part.partition(":")
        start, _, end = ends.partition(">")
        try:
            a, b = int(start) - 1, int(end) - 1
        except ValueError:
            continue
        if 0 <= a < count and 0 <= b < count and a != b:
            links.append((a, b, label.strip()))
    return links


def places(count, width, height, layout):
    if layout == "ligne":
        return [(width * (0.12 + 0.76 * i / max(count - 1, 1)), height * 0.58) for i in range(count)]
    cx, cy, radius = width / 2, height * 0.58, height * 0.3
    return [
        (cx + radius * 1.6 * math.cos(2 * math.pi * i / count - math.pi / 2),
         cy + radius * math.sin(2 * math.pi * i / count - math.pi / 2))
        for i in range(count)
    ]


def arrow(context, start, end, shown, gap, color, height):
    (x0, y0), (x1, y1) = start, end
    length = math.hypot(x1 - x0, y1 - y0) or 1.0
    ux, uy = (x1 - x0) / length, (y1 - y0) / length
    sx, sy = x0 + ux * gap, y0 + uy * gap
    reach = (length - 2 * gap) * shown
    ex, ey = sx + ux * reach, sy + uy * reach
    # Un texte laisse un point courant : sans chemin neuf, il serait relié.
    context.new_path()
    context.set_source_rgba(*rgba(color))
    context.set_line_width(height * 0.005)
    context.move_to(sx, sy)
    context.line_to(ex, ey)
    context.stroke()
    head = height * 0.025
    context.move_to(ex, ey)
    context.line_to(ex - ux * head - uy * head * 0.6, ey - uy * head + ux * head * 0.6)
    context.line_to(ex - ux * head + uy * head * 0.6, ey - uy * head - ux * head * 0.6)
    context.close_path()
    context.fill()
    return (sx + ex) / 2, (sy + ey) / 2


def investigation(context, width, height, t, values):
    clear(context, width, height, values.get("background", "#00000000"))
    title(context, width, height, t, values)
    names = [part.strip() for part in str(values.get("nodes", "")).split(";") if part.strip()]
    if not names:
        return
    spots = places(len(names), width, height, values.get("layout", "cercle"))
    links = parse_links(values.get("links", ""), len(names))
    radius = height * 0.075
    ink = values.get("text_color", "#ffffffff")
    # Les nœuds d'abord, l'un après l'autre ; puis les flèches.
    for index, link in enumerate(links):
        start = 0.45 + 0.5 * index / max(len(links), 1)
        shown = ease(window(t, start, start + 0.5 / max(len(links), 1)))
        if shown <= 0:
            continue
        a, b, label = link
        middle = arrow(context, spots[a], spots[b], shown, radius * 1.1,
                       values.get("link_color", "#ef233cff"), height)
        if shown >= 1 and label:
            text(context, label, middle[0], middle[1] - height * 0.015, height * 0.032, ink, "center")
    for index, (name, (x, y)) in enumerate(zip(names, spots)):
        start = 0.08 + 0.35 * index / len(names)
        shown = ease(window(t, start, start + 0.12))
        if shown <= 0:
            continue
        context.new_path()
        context.set_source_rgba(*rgba(values.get("node_color", "#2b2d42ff")))
        context.arc(x, y, radius * shown, 0, 2 * math.pi)
        context.fill_preserve()
        context.set_source_rgba(*rgba(values.get("link_color", "#ef233cff")))
        context.set_line_width(height * 0.004)
        context.stroke()
        if shown >= 1:
            text(context, name, x, y + radius + height * 0.045, height * 0.035, ink, "center")


GENERATORS = {"courbe": curve, "barres": bars, "enquete": investigation}
