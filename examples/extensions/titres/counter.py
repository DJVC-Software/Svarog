"""Le compteur : un nombre qui monte jusqu'à sa cible en freinant, un
petit saut quand il l'atteint, une légende dessous.

Le nombre reste calé sur la largeur de sa valeur finale : les chiffres
poussent vers la gauche, comme un compteur, au lieu de faire trembler
le bloc à chaque chiffre gagné.
"""

from draw import clear, ease, ease_out, face, fit, measure, number, place, rgba, window, write

SEPARATORS = {"espace": "\u202f", "virgule": ",", "point": ".", "aucun": ""}


def spelled(amount, decimals, separator):
    """Le nombre écrit avec ses décimales et son séparateur de milliers ;
    la virgule décimale à la française, sauf si les milliers la prennent."""
    text = f"{abs(amount):,.{decimals}f}"
    whole, _, tail = text.partition(".")
    whole = whole.replace(",", SEPARATORS.get(separator, "\u202f"))
    mark = "." if separator == "virgule" else ","
    sign = "-" if amount < 0 and round(abs(amount), decimals) > 0 else ""
    return sign + whole + (mark + tail if tail else "")


def reading(clock, values):
    """La valeur affichée à cet instant, et le saut de l'arrivée (0..1)."""
    start, end = number(values, "start", 0), number(values, "end", 100000)
    length = max(number(values, "count", 2.5), 0.05)
    done = window(clock.since(clock.entry * 0.5), 0.0, length)
    amount = start + (end - start) * ease_out(done)
    landed = clock.since(clock.entry * 0.5 + length)
    bounce = window(landed, 0.0, 0.35) if done >= 1 else 0.0
    return amount, bounce


def counter(context, width, height, clock, values):
    clear(context, width, height)
    decimals = int(min(max(number(values, "decimals", 0), 0), 3))
    separator = values.get("separator", "espace")
    prefix, suffix = str(values.get("prefix", "")), str(values.get("suffix", ""))
    final = prefix + spelled(number(values, "end", 100000), decimals, separator) + suffix
    size = fit(context, values, final, height * number(values, "size", 16) / 100, width * 0.88)
    final_w, _ = measure(context, final)
    label = str(values.get("label", ""))
    block_h = size * (1.0 + (0.7 if label else 0.1))
    x, y = place(values.get("position", "centre"), (width, height), (final_w, block_h))
    come, go = clock.entering(), clock.leaving()
    fade = ease(come) * (1 - ease(go))
    rise = (1 - ease(come)) * size * 0.3
    amount, bounce = reading(clock, values)
    # Un saut bref à l'arrivée : grossit puis revient.
    pop = 1 + 0.08 * (1 - abs(2 * bounce - 1)) if 0 < bounce < 1 else 1.0
    shown = prefix + spelled(amount, decimals, separator) + suffix
    shown_w, _ = measure(context, shown)
    baseline = y + size * 0.85 + rise
    context.save()
    context.translate(x + final_w, baseline - size * 0.35)
    context.scale(pop, pop)
    write(context, shown, -shown_w, size * 0.35, rgba(values.get("text_color", "#ffffffff"), fade))
    context.restore()
    bar = ease(window(bounce, 0.0, 1.0)) if bounce else 0.0
    context.set_source_rgba(*rgba(values.get("accent", "#4fd1a5ff"), fade))
    context.rectangle(x, baseline + size * 0.14, final_w * bar, size * 0.05)
    context.fill()
    if label:
        face(context, values, size * 0.3, bold=False)
        label_w, _ = measure(context, label)
        write(context, label, x + (final_w - label_w) / 2, baseline + size * 0.62,
              rgba(values.get("label_color", "#d8d8d8ff"), fade))
