#!/usr/bin/env python3
"""Record the README demo: assets/write-open-demo.mp4 (1080p) and assets/write-open-demo.gif.

Each chapter replays scripted input in Rune's headless runtime, from a demo scene, and the
frames are framed as a window with a title, a caption and the keys being pressed. The same
timeline drives the app and the drawn pointer, so the two always agree.

Needs Pillow and ffmpeg. Run from the project root:

    python3 scripts/record-demo.py
"""

import json
import math
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
FPS = 30
SIZE = (1152, 605)  # window, in points
SCALE = 1.5  # points to pixels in the 1080p frame
CANVAS = (1920, 1080)
ORIGIN = (96, 100)  # window's top left in the frame
FADE = 8  # frames of crossfade into each chapter
REST = (1010.0, 300.0)  # where the pointer waits, clear of the page

FONT = ROOT / "assets/fonts/openmono/OpenMono-Regular.ttf"
FONT_BOLD = ROOT / "assets/fonts/openmono/OpenMono-SemiBold.ttf"
INK = (232, 220, 207)
MUTED = (150, 146, 166)


class Chapter:
    def __init__(self, title, caption, duration, scene=None):
        self.title = title
        self.caption = caption
        self.duration = duration
        self.scene = scene
        self.events = []
        self.keys = []  # (time, label)
        self.taps = []  # times
        self.path = [(0.0, *REST)]  # (time, x, y) in points

    def pointer_at(self, t):
        path = self.path
        if t <= path[0][0]:
            return path[0][1:]
        for (t0, x0, y0), (t1, x1, y1) in zip(path, path[1:]):
            if t0 <= t <= t1:
                k = 0.0 if t1 == t0 else (t - t0) / (t1 - t0)
                return x0 + (x1 - x0) * k, y0 + (y1 - y0) * k
        return path[-1][1:]

    def move(self, t, x, y, dur=0.5, button=False):
        """Glide the pointer to (x, y), easing in and out, sending a move every frame."""
        _, x0, y0 = self.path[-1]
        steps = max(1, round(dur * 60))
        for step in range(1, steps + 1):
            k = step / steps
            k = k * k * (3 - 2 * k)
            at = t + dur * step / steps
            px, py = x0 + (x - x0) * k, y0 + (y - y0) * k
            self.path.append((at, px, py))
            self.events.append({"t": round(at, 4), "type": "move", "x": px, "y": py})
        return t + dur

    def tap(self, t, x, y, dur=0.5):
        t = self.move(t, x, y, dur)
        self.events.append({"t": round(t + 0.12, 4), "type": "tap", "x": x, "y": y})
        self.taps.append(t + 0.12)
        self.path.append((t + 0.12, x, y))
        return t + 0.12

    def drag(self, t, start, end, dur=0.45):
        t = self.move(t, *start, dur=0.45)
        self.events.append({"t": round(t + 0.08, 4), "type": "down", "x": start[0], "y": start[1]})
        self.path.append((t + 0.08, *start))
        t = self.move(t + 0.08, *end, dur=dur)
        self.events.append({"t": round(t + 0.04, 4), "type": "up", "x": end[0], "y": end[1]})
        self.path.append((t + 0.04, *end))
        return t + 0.04

    def key(self, t, name, label, **mods):
        self.events.append({"t": t, "type": "key", "name": name, **mods})
        self.keys.append((t, label))
        return t


def chapters():
    out = []

    c = Chapter(
        "Leave Focus, and the marks draw in",
        "Press Esc or click the word count. Each mark traces in, down the page.",
        3.0,
        scene="focus",
    )
    c.key(0.8, "Escape", "Esc")
    out.append(c)

    c = Chapter("Swap a word in place", "Hover a marked word. Use the arrow keys to try another.", 3.4)
    c.move(0.25, 610, 197, dur=0.6)
    c.key(1.35, "Right", "→")
    c.key(2.2, "Right", "→")
    c.move(2.6, *REST, dur=0.6)
    out.append(c)

    c = Chapter(
        "Click a mark to see every version",
        "Click an underline to open Alternatives. The caret stays in the draft.",
        3.4,
    )
    c.tap(0.25, 620, 366, dur=0.65)
    c.move(1.9, *REST, dur=0.7)
    out.append(c)

    c = Chapter("Ghost a passage", "Select a passage and press Ctrl+/. It fades but stays in the draft.", 3.6)
    t = c.drag(0.2, (677, 298), (461, 350), dur=0.55)
    t = c.move(t + 0.15, *REST, dur=0.5)
    c.key(t + 0.15, "/", "Ctrl + /", ctrl=True)
    out.append(c)

    c = Chapter("Set a sentence aside", "Press Ctrl+Shift+X. The sentence waits in Overflow.", 3.6)
    t = c.drag(0.2, (677, 220), (668, 246), dur=0.5)
    t = c.move(t + 0.15, *REST, dur=0.5)
    c.key(t + 0.15, "x", "Ctrl + Shift + X", ctrl=True, shift=True)
    out.append(c)

    c = Chapter(
        "Preview a tighter draft",
        "Lab shows its cuts in place. Make them when you are ready.",
        3.4,
        scene="trim",
    )
    c.tap(0.3, 338, 539, dur=0.8)
    c.move(1.9, *REST, dur=0.7)
    out.append(c)

    c = Chapter(
        "Remove a version, and it bursts",
        "Press Backspace after a version to remove it. Cmd+Z brings it back.",
        3.6,
    )
    t = c.tap(0.25, 651, 197, dur=0.6)
    t = c.move(t + 0.1, 690, 250, dur=0.35)
    c.key(1.55, "Backspace", "⌫")
    out.append(c)

    return out


def capture(chapter, index, work):
    script = work / f"chapter-{index}.json"
    script.write_text(json.dumps(chapter.events + [{"t": chapter.duration, "type": "mark", "name": "end"}]))
    frames = work / f"chapter-{index}"
    count = round(chapter.duration * FPS)
    command = [
        "cargo", "run", "--locked", "-q", "--",
        "--size", f"{SIZE[0]}x{SIZE[1]}", "--scale", str(SCALE),
        "--script", str(script), "--frames", str(count), "--fps", str(FPS),
        "--start", "0", "--out", str(frames),
    ]
    if chapter.scene:
        command[5:5] = ["--scene", chapter.scene]
    subprocess.run(command, cwd=ROOT, check=True, stderr=subprocess.DEVNULL)
    return sorted(frames.glob("frame_*.png"))


def backdrop():
    w, h = CANVAS
    top, bottom = (11, 15, 31), (19, 18, 40)
    image = Image.new("RGB", CANVAS)
    draw = ImageDraw.Draw(image)
    for y in range(h):
        k = y / (h - 1)
        draw.line([(0, y), (w, y)], fill=tuple(round(a + (b - a) * k) for a, b in zip(top, bottom)))
    glow = Image.new("L", CANVAS, 0)
    ImageDraw.Draw(glow).ellipse([w * 0.15, -h * 0.4, w * 0.85, h * 0.55], fill=38)
    glow = glow.filter(ImageFilter.GaussianBlur(160))
    image = Image.composite(Image.new("RGB", CANVAS, (78, 72, 140)), image, glow)
    ww, wh = round(SIZE[0] * SCALE), round(SIZE[1] * SCALE)
    shadow = Image.new("L", CANVAS, 0)
    x, y = ORIGIN
    ImageDraw.Draw(shadow).rounded_rectangle([x, y + 18, x + ww, y + wh + 18], 18, fill=150)
    shadow = shadow.filter(ImageFilter.GaussianBlur(28))
    return Image.composite(Image.new("RGB", CANVAS, (2, 3, 10)), image, shadow)


def window_mask():
    ww, wh = round(SIZE[0] * SCALE), round(SIZE[1] * SCALE)
    mask = Image.new("L", (ww, wh), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, ww - 1, wh - 1], 16, fill=255)
    return mask


def cursor_sprite():
    s = 3  # draw large, then shrink, for smooth edges
    points = [(0, 0), (0, 17), (4.2, 13.2), (7, 19.5), (9.6, 18.4), (6.9, 12.2), (12.4, 12.2)]
    image = Image.new("RGBA", (16 * s, 22 * s), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    scaled = [(1.5 * s + x * s, 1.5 * s + y * s) for x, y in points]
    draw.polygon(scaled, fill=(255, 255, 255, 255), outline=(0, 0, 0, 255), width=s)
    return image.resize((round(16 * 1.45), round(22 * 1.45)), Image.LANCZOS)


def keycap(draw, label, alpha, font, right, baseline):
    pad_x, height = 14, 34
    width = draw.textlength(label, font=font) + pad_x * 2
    box = [right - width, baseline - height, right, baseline]
    fill = tuple(round(c * alpha + b * (1 - alpha)) for c, b in zip((30, 35, 64), (19, 18, 40)))
    edge = tuple(round(c * alpha + b * (1 - alpha)) for c, b in zip((70, 78, 118), (19, 18, 40)))
    text = tuple(round(c * alpha + b * (1 - alpha)) for c, b in zip(INK, (19, 18, 40)))
    draw.rounded_rectangle(box, 8, fill=fill, outline=edge, width=2)
    draw.text((box[0] + pad_x, baseline - height / 2), label, font=font, fill=text, anchor="lm")


def compose(chapter, paths, base, mask, sprite, fonts, previous):
    title, caption, brand, small, cap = fonts
    ww, wh = mask.size
    for index, path in enumerate(paths):
        t = index / FPS
        frame = base.copy()
        shot = Image.open(path).convert("RGB")
        if shot.size != mask.size:
            shot = shot.resize(mask.size, Image.LANCZOS)
        frame.paste(shot, ORIGIN, mask)
        draw = ImageDraw.Draw(frame)
        x0, y0 = ORIGIN
        draw.rounded_rectangle([x0, y0, x0 + ww - 1, y0 + wh - 1], 16, outline=(52, 56, 84), width=1)
        for i, color in enumerate([(255, 95, 87), (254, 188, 46), (40, 200, 64)]):
            cx, cy = x0 + 24 + i * 22, y0 + 30
            draw.ellipse([cx - 7, cy - 7, cx + 7, cy + 7], fill=color)

        draw.text((x0, 52), chapter.title, font=title, fill=INK, anchor="lm")
        right = x0 + ww
        draw.text((right, 44), "Write_Open", font=brand, fill=INK, anchor="rm")
        draw.text((right, 66), "BUILT WITH RUNE", font=small, fill=MUTED, anchor="rm")
        draw.text((x0, 1040), chapter.caption, font=caption, fill=MUTED, anchor="lm")
        shown = [(at, label) for at, label in chapter.keys if at <= t < at + 1.1]
        if shown:
            at, label = shown[-1]
            age = t - at
            alpha = min(1.0, age / 0.08, (1.1 - age) / 0.25)
            keycap(draw, label, max(0.0, alpha), cap, right, 1057)

        px, py = chapter.pointer_at(t)
        px, py = x0 + px * SCALE, y0 + py * SCALE
        for at in chapter.taps:
            age = t - at
            if 0 <= age < 0.35:
                r = 8 + age * 70
                a = round(255 * (1 - age / 0.35) * 0.55)
                ring = Image.new("RGBA", CANVAS, (0, 0, 0, 0))
                ImageDraw.Draw(ring).ellipse([px - r, py - r, px + r, py + r], outline=(255, 255, 255, a), width=3)
                frame.paste(ring, (0, 0), ring)
        frame.paste(sprite, (round(px - 2), round(py - 2)), sprite)

        if previous is not None and index < FADE:
            frame = Image.blend(previous, frame, (index + 1) / (FADE + 1))
        yield frame


def main():
    if not shutil.which("ffmpeg"):
        sys.exit("ffmpeg is needed to encode the demo.")
    work = Path(tempfile.mkdtemp(prefix="write-open-demo-"))
    out = work / "composed"
    out.mkdir()
    base, mask, sprite = backdrop(), window_mask(), cursor_sprite()
    fonts = (
        ImageFont.truetype(str(FONT_BOLD), 30),
        ImageFont.truetype(str(FONT), 22),
        ImageFont.truetype(str(FONT_BOLD), 22),
        ImageFont.truetype(str(FONT), 13),
        ImageFont.truetype(str(FONT_BOLD), 18),
    )
    previous, written = None, 0
    for index, chapter in enumerate(chapters()):
        print(f"Recording: {chapter.title}")
        paths = capture(chapter, index, work)
        for frame in compose(chapter, paths, base, mask, sprite, fonts, previous):
            frame.save(out / f"frame_{written:05d}.png", compress_level=1)
            previous = frame
            written += 1
    for _ in range(FPS // 2):  # rest on the last frame
        previous.save(out / f"frame_{written:05d}.png", compress_level=1)
        written += 1

    mp4, gif = ROOT / "assets/write-open-demo.mp4", ROOT / "assets/write-open-demo.gif"
    frames = str(out / "frame_%05d.png")
    subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-y", "-framerate", str(FPS), "-i", frames,
         "-c:v", "libx264", "-preset", "slow", "-crf", "20", "-pix_fmt", "yuv420p",
         "-movflags", "+faststart", str(mp4)],
        check=True,
    )
    palette = work / "palette.png"
    scale = "fps=15,scale=960:-1:flags=lanczos"
    subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-y", "-i", str(mp4),
         "-vf", f"{scale},palettegen=max_colors=128:stats_mode=diff", str(palette)],
        check=True,
    )
    subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-y", "-i", str(mp4), "-i", str(palette),
         "-lavfi", f"{scale}[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle",
         str(gif)],
        check=True,
    )
    shutil.rmtree(work)
    print(f"Wrote {mp4.relative_to(ROOT)} and {gif.relative_to(ROOT)} ({written / FPS:.1f} s).")


if __name__ == "__main__":
    main()
