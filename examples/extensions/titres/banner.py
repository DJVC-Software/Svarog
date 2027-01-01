"""Le bandeau bas : un nom, une fonction, et la barre qui glisse.

La barre de couleur entre par le côté de l'image, le cartouche s'ouvre
depuis elle, le nom glisse hors de la barre, puis la fonction paraît.
La sortie rejoue l'entrée à l'envers.
"""

from draw import clear, ease, face, fit, measure, number, place, rgba, window, write


def layout(context, width, height, values):
    """Les tailles du bandeau : police du nom, de la fonction, marges, boîte."""
    size = height * number(values, "size", 6) / 100
    name, role = str(values.get("name", "")), str(values.get("role", ""))
    size = fit(context, values, name, size, width * 0.7)
    name_w, _ = measure(context, name)
    face(context, values, size * 0.58, bold=False)
    role_w, _ = measure(context, role) if role else (0.0, 0.0)
    pad = size * 0.45
    bar = size * 0.16
    box_w = max(name_w, role_w) + pad * 2
    box_h = size * 1.15 + (size * 0.85 if role else 0) + pad * 1.2
    return {"size": size, "pad": pad, "bar": bar, "box": (box_w, box_h)}


def banner(context, width, height, clock, values):
    clear(context, width, height)
    sizes = layout(context, width, height, values)
    box_w, box_h = sizes["box"]
    bar, pad, size = sizes["bar"], sizes["pad"], sizes["size"]
    position = values.get("position", "bas gauche")
    x, y = place(position, (width, height), (box_w + bar, box_h))
    right = "droite" in str(position)
    come, go = clock.entering(), clock.leaving()
    # La barre glisse depuis le bord le plus proche, puis repart par lui.
    slide = ease(window(come, 0.0, 0.45)) * (1 - ease(window(go, 0.45, 1.0)))
    travel = (width - x) if right else (x + bar)
    bar_x = x + box_w if right else x
    bar_x += (1 - slide) * (travel if right else -travel)
    opened = ease(window(come, 0.3, 0.8)) * (1 - ease(window(go, 0.0, 0.6)))
    shown_w = box_w * opened
    box_x = x + box_w - shown_w if right else x + bar
    context.set_source_rgba(*rgba(values.get("box_color", "#101418d9")))
    context.rectangle(box_x, y, shown_w, box_h)
    context.fill()
    # Le texte n'existe que dans la part ouverte : il sort de la barre.
    context.save()
    context.rectangle(box_x, y, shown_w, box_h)
    context.clip()
    lag = (1 - ease(window(come, 0.4, 0.9))) * box_w * 0.5
    text_x = x + pad + (lag if right else -lag) + (0 if right else bar)
    face(context, values, size)
    write(context, str(values.get("name", "")), text_x, y + pad * 0.6 + size,
          rgba(values.get("text_color", "#ffffffff")))
    role_fade = ease(window(come, 0.6, 1.0))
    face(context, values, size * 0.58, bold=False)
    write(context, str(values.get("role", "")), text_x, y + pad * 0.6 + size * 1.95,
          rgba(values.get("role_color", "#c8d0d8ff"), role_fade))
    context.restore()
    context.set_source_rgba(*rgba(values.get("accent", "#e4572eff")))
    context.rectangle(bar_x, y, bar, box_h)
    context.fill()
