#!/usr/bin/env python3
"""Draws 16 invented photos of several shapes and puts them into `many-photos.zip`,
a tour package with the track and the notes of `zugspitze-mini.zip`. Needs Pillow."""

import io
import json
import math
import random
import uuid
import zipfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).parent
NAME = "Viele Fotos"
SIZES = [(480, 640), (640, 480), (720, 360), (660, 440), (640, 480)]


def draw(number: int) -> bytes:
    """Hills below a sky, with the number of the photo."""
    w, h = SIZES[number % len(SIZES)]
    image = Image.new("RGB", (w, h))
    pen = ImageDraw.Draw(image)
    sky = (90 + random.randrange(80), 140 + random.randrange(60), 200 + random.randrange(50))
    for y in range(h):
        pen.line([(0, y), (w, y)], fill=tuple(int(c + (255 - c) * y / h * 0.7) for c in sky))
    for layer in range(3):
        base, height, turn = h * (0.45 + 0.15 * layer), h * 0.09, random.random() * 6
        ridge = [(x, base + height * math.sin(x / w * (4 + layer * 2) + turn)) for x in range(0, w + 8, 8)]
        green = (60 - 15 * layer + random.randrange(30), 110 - 20 * layer + random.randrange(40), 60)
        pen.polygon([*ridge, (w, h), (0, h)], fill=green)
    font = ImageFont.load_default(size=90)
    pen.text((w / 2, h / 2), str(number + 1), font=font, fill="white", anchor="mm", stroke_width=3, stroke_fill="black")
    jpeg = io.BytesIO()
    image.save(jpeg, "JPEG", quality=80)
    return jpeg.getvalue()


def main() -> None:
    random.seed(3)
    with zipfile.ZipFile(HERE / "zugspitze-mini.zip") as package:
        files = {name: package.read(name) for name in package.namelist() if not name.startswith("fotos/")}
    tour = json.loads(files["tour.json"])
    old = tour["tour"]["id"]
    tour["tour"] |= {"id": str(uuid.UUID(int=uuid.UUID(old).int + 1)), "name": NAME}
    first = next(m for m in tour["media"] if m["kind"] == "photo")
    photos = []
    for i in range(16):
        new = str(uuid.UUID(int=0x01A2236B99FC70D8ABA2BFED18000000 + i))
        photo = {key: value.replace(first["id"], new) if isinstance(value, str) else value for key, value in first.items()}
        photos.append(photo | {"time_ms": tour["tour"]["started_at_ms"] + i * 90_000})
        files[f"fotos/{new}.jpg"] = draw(i)
    tour["media"] = photos + [m for m in tour["media"] if m["kind"] != "photo"]
    files["tour.json"] = json.dumps(tour, indent=2, ensure_ascii=False).encode()
    # Base reads the notes from tour.json; this one is for people.
    files["notizen.md"] = f"# {NAME}\n".encode()
    with zipfile.ZipFile(HERE / "many-photos.zip", "w", zipfile.ZIP_DEFLATED) as package:
        for name, data in files.items():
            package.writestr(zipfile.ZipInfo(name), data)


if __name__ == "__main__":
    main()
