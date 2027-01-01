"""Le titre d'ouverture : un gros texte qui paraît lettre par lettre, ou
qui arrive en zoom, un sous-titre dessous, un trait qui s'étire.

Pendant qu'il tient, le titre grossit à peine : une image figée paraît
morte à côté d'une vidéo qui bouge.
"""

from draw import clear, ease, face, fit, measure, number, overshoot, rgba, window, write


def anchor(position, height, block):
    """L'ordonnée du haut du bloc, selon la position choisie."""
    if position == "haut":
        return height * 0.12
    if position == "bas":
        return height * 0.88 - block
    return (height - block) / 2


def letters(context, words, start_x, baseline, style):
    """Chaque lettre monte et paraît à son tour ; `style` porte la couleur,
    l'ombre, l'avance et la taille."""
    count = max(len(words), 1)
    for index, letter in enumerate(words):
        start = 0.8 * index / count
        shown = ease(window(style["come"], start, start + 0.2 + 0.8 / count))
        if shown <= 0:
            continue
        offset, _ = measure(context, words[:index])
        rise = (1 - shown) * style["size"] * 0.35
        if style["shadow"]:
            write(context, letter, start_x + offset + style["size"] * 0.04,
                  baseline + rise + style["size"] * 0.05, (0, 0, 0, 0.45 * shown * style["fade"]))
        write(context, letter, start_x + offset, baseline + rise,
              rgba(style["color"], shown * style["fade"]))


def zoomed(context, words, center, baseline, style):
    """Le texte entier, qui grandit depuis son centre en dépassant un peu."""
    scale = 0.35 + 0.65 * overshoot(window(style["come"], 0.0, 1.0))
    fade = ease(window(style["come"], 0.0, 0.4)) * style["fade"]
    advance, _ = measure(context, words)
    context.save()
    context.translate(center, baseline - style["size"] * 0.35)
    context.scale(scale, scale)
    if style["shadow"]:
        write(context, words, -advance / 2 + style["size"] * 0.04, style["size"] * 0.4,
              (0, 0, 0, 0.45 * fade))
    write(context, words, -advance / 2, style["size"] * 0.35, rgba(style["color"], fade))
    context.restore()


def opening(context, width, height, clock, values):
    clear(context, width, height)
    words, under = str(values.get("text", "")), str(values.get("subtitle", ""))
    come, go = clock.entering(), clock.leaving()
    # Une lente poussée pendant la tenue, puis la sortie qui s'envole.
    drift = 1 + 0.04 * clock.since(clock.entry) / max(clock.total, 1) + 0.15 * ease(go)
    size = fit(context, values, words, height * number(values, "size", 13) / 100 * drift,
               width * 0.88)
    sub_size = size * 0.3
    block = size * (1.0 + (0.75 if under else 0.2))
    top = anchor(values.get("position", "centre"), height, block)
    baseline = top + size * 0.8
    advance, _ = measure(context, words)
    style = {"come": come, "fade": 1 - ease(go), "size": size,
             "color": values.get("text_color", "#ffffffff"), "shadow": values.get("shadow", True)}
    if values.get("animation", "lettre par lettre") == "zoom":
        zoomed(context, words, width / 2, baseline, style)
    else:
        letters(context, words, (width - advance) / 2, baseline, style)
    line = ease(window(come, 0.55, 1.0)) * style["fade"]
    line_w = advance * 0.6 * line
    context.set_source_rgba(*rgba(values.get("accent", "#e4572eff"), style["fade"]))
    context.rectangle((width - line_w) / 2, baseline + size * 0.25, line_w, size * 0.06)
    context.fill()
    if under:
        face(context, values, sub_size, bold=False)
        sub_w, _ = measure(context, under)
        sub_fade = ease(window(come, 0.7, 1.0)) * style["fade"]
        write(context, under, (width - sub_w) / 2, baseline + size * 0.25 + sub_size * 1.6,
              rgba(values.get("subtitle_color", "#e6e6e6ff"), sub_fade))
