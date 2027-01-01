"""L'appel à s'abonner : un bouton qui saute à l'écran, le nom de la
chaîne au-dessus, un curseur qui vient cliquer, le bouton qui passe à
« Abonné » avec sa coche, et la cloche qui sonne.
"""

import math

from draw import (clear, ease, face, fit, measure, number, overshoot, place, rgba, rounded,
                  window, write)


def cursor(context, tip, size, fade):
    """Une flèche de pointeur, pointe en `tip`, blanche cernée de noir."""
    x, y = tip
    shape = [(0, 0), (0, 1.0), (0.26, 0.76), (0.44, 1.12), (0.58, 1.05), (0.40, 0.70),
             (0.74, 0.70)]
    context.new_path()
    for index, (dx, dy) in enumerate(shape):
        point = (x + dx * size, y + dy * size)
        (context.move_to if index == 0 else context.line_to)(*point)
    context.close_path()
    context.set_source_rgba(1, 1, 1, fade)
    context.fill_preserve()
    context.set_source_rgba(0, 0, 0, fade)
    context.set_line_width(size * 0.07)
    context.stroke()


def bell(context, center, size, swing, color):
    """Une cloche qui se balance de `swing` radians autour de son anneau."""
    x, y = center
    context.save()
    context.translate(x, y - size * 0.5)
    context.rotate(swing)
    context.new_path()
    context.move_to(-size * 0.42, size * 0.72)
    context.curve_to(-size * 0.30, size * 0.55, -size * 0.38, size * 0.02, 0, size * 0.02)
    context.curve_to(size * 0.38, size * 0.02, size * 0.30, size * 0.55, size * 0.42, size * 0.72)
    context.close_path()
    context.set_source_rgba(*color)
    context.fill()
    context.arc(0, size * 0.84, size * 0.11, 0, 2 * math.pi)
    context.fill()
    context.arc(0, size * 0.0, size * 0.07, 0, 2 * math.pi)
    context.fill()
    context.restore()


def check(context, x, middle, size, color):
    context.new_path()
    context.move_to(x, middle)
    context.line_to(x + size * 0.35, middle + size * 0.35)
    context.line_to(x + size, middle - size * 0.4)
    context.set_source_rgba(*color)
    context.set_line_width(size * 0.2)
    context.stroke()


def button(context, values, geometry, state):
    """Le bouton, avant ou après le clic ; `geometry` dit où, `state` combien."""
    x, y, button_w, button_h, size = geometry
    clicked, fade = state
    idle = rgba(values.get("button_color", "#e5302aff"), fade)
    done = rgba(values.get("done_color", "#3c3c3cff"), fade)
    color = tuple(a + (b - a) * clicked for a, b in zip(idle, done))
    rounded(context, x, y, button_w, button_h, button_h / 2)
    context.set_source_rgba(*color)
    context.fill()
    words = str(values.get("done_text" if clicked >= 0.5 else "text", ""))
    face(context, values, size)
    words_w, _ = measure(context, words)
    mark = size * 0.75 if clicked >= 0.5 else 0.0
    left = x + (button_w - words_w - mark * 1.4) / 2
    ink = rgba(values.get("text_color", "#ffffffff"), fade)
    if mark:
        check(context, left, y + button_h / 2, mark, ink)
    write(context, words, left + mark * 1.4, y + button_h / 2 + size * 0.36, ink)


def call(context, width, height, clock, values):
    clear(context, width, height)
    size = fit(context, values, str(values.get("text", "")),
               height * number(values, "size", 6) / 100, width * 0.5)
    widest = max(measure(context, str(values.get(key, "")))[0] for key in ("text", "done_text"))
    button_w, button_h = widest + size * 2.6, size * 2.0
    icon = size * 1.6 if values.get("bell", True) else 0.0
    channel = str(values.get("channel", ""))
    above = size * 1.3 if channel else 0.0
    box = (button_w + icon * 1.3, button_h + above)
    x, y = place(values.get("position", "bas centre"), (width, height), box)
    come, go = clock.entering(), clock.leaving()
    fade = ease(window(come, 0.0, 0.5)) * (1 - ease(go))
    pop = overshoot(come) * (1 - 0.3 * ease(go))
    click_at = max(number(values, "click", 1.5), clock.entry)
    pressed = window(clock.now, click_at - 0.08, click_at + 0.08)
    squash = 1 - 0.08 * math.sin(math.pi * pressed)
    context.save()
    context.translate(x + box[0] / 2, y + above + button_h / 2)
    context.scale(pop * squash, pop * squash)
    context.translate(-box[0] / 2, -(above + button_h / 2))
    if channel:
        face(context, values, size * 0.8, bold=False)
        write(context, channel, size * 0.4, size * 0.8, rgba(values.get("text_color", "#ffffffff"), fade))
    button(context, values, (0, above, button_w, button_h, size), (ease(pressed), fade))
    if icon:
        ringing = clock.since(click_at) if pressed >= 1 else 0.0
        swing = 0.5 * math.sin(ringing * 18) * math.exp(-ringing * 2.5) if ringing else 0.0
        bell(context, (button_w + icon * 0.8, above + button_h / 2 + icon * 0.05), icon, swing,
             rgba(values.get("text_color", "#ffffffff"), fade))
    context.restore()
    if values.get("pointer", True):
        travel = ease(window(clock.now, clock.entry, click_at - 0.05))
        target = (x + button_w * 0.72, y + above + button_h * 0.62)
        start = (target[0] + width * 0.22, target[1] + height * 0.06)
        tip = tuple(s + (t - s) * travel for s, t in zip(start, target))
        cursor(context, tip, size * 1.3, fade * ease(window(clock.now, clock.entry, clock.entry + 0.3)))
