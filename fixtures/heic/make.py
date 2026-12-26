#!/usr/bin/env python3
"""Makes tiny tiled HEIC files, built like those of an iPhone, for the tests of
Base's picture conversion. No photo is involved: the picture is drawn here.

    python3 fixtures/heic/make.py <folder>

Needs ffmpeg with libx265. The picture is 144 x 100 pixels: the left half is
red above and green below, the right half blue above and yellow below, with a
white bar at x 64..80, across a seam between tiles. It is cut into 3 x 2 tiles of 64
pixels, so its right and bottom edges are cropped (192 x 128 are stored).
"""

import struct
import subprocess
import sys
import tempfile
from pathlib import Path

WIDTH, HEIGHT, TILE, COLUMNS, ROWS = 144, 100, 64, 3, 2


def box(kind, body):
    return struct.pack(">I", len(body) + 8) + kind + body


def full(kind, version, flags, body):
    return box(kind, bytes([version]) + flags.to_bytes(3, "big") + body)


def find(data, path):
    if not path:
        return data
    at = 0
    while at + 8 <= len(data):
        size, kind = struct.unpack(">I4s", data[at : at + 8])
        body = data[at + 8 : at + size]
        if kind == path[0]:
            skip = {b"stsd": 8, b"hvc1": 78}.get(kind, 0)
            return find(body[skip:], path[1:])
        at += size
    raise ValueError(path)


def encode(filters, work, matrix=None):
    """One HEVC picture: its decoder configuration and its data. With `matrix`
    it is converted with that YUV matrix and says so."""
    out = Path(work) / "tile.mp4"
    params = "log-level=none:info=0"
    convert = []
    if matrix:
        params += f":colormatrix={matrix}:colorprim={matrix}:transfer={matrix}"
        convert = ["-vf", f"scale=out_color_matrix={matrix}"]
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", filters, *convert]
        + ["-frames:v", "1", "-pix_fmt", "yuv420p", "-c:v", "libx265", "-crf", "12"]
        + ["-x265-params", params, "-tag:v", "hvc1", out],
        check=True,
    )
    data = out.read_bytes()
    config = [b"moov", b"trak", b"mdia", b"minf", b"stbl", b"stsd", b"hvc1", b"hvcC"]
    return find(data, config), find(data, [b"mdat"])


def picture():
    half, middle = WIDTH // 2, HEIGHT // 2
    boxes = [
        (0, 0, half, middle, "red"),
        (half, 0, TILE * COLUMNS - half, middle, "blue"),
        (0, middle, half, TILE * ROWS - middle, "green"),
        (half, middle, TILE * COLUMNS - half, TILE * ROWS - middle, "yellow"),
        (64, 0, 16, TILE * ROWS, "white"),
    ]
    drawn = ",".join(f"drawbox={x}:{y}:{w}:{h}:{c}:fill" for x, y, w, h, c in boxes)
    return f"color=black:size={TILE * COLUMNS}x{TILE * ROWS},format=rgb24,{drawn}"


def exif(orientation):
    """An Exif item as an iPhone writes it: the orientation that `irot` has too."""
    tiff = b"MM\0*\0\0\0\x08" + struct.pack(">HHHIHHI", 1, 0x0112, 3, 1, orientation, 0, 0)
    return struct.pack(">I", 6) + b"Exif\0\0" + tiff


def container(primary, items, derived, references, properties, own):
    """The file. `items` are (id, kind, data), `derived` the (id, data) of each
    grid; `own` names each item's properties by their place, from 1."""

    def infe(item, kind, hidden=False):
        body = struct.pack(">HH4s", item, 0, kind) + b"\0"
        return full(b"infe", 2, 1 if hidden else 0, body)

    entries = [infe(i, kind, bool(derived) and kind == b"hvc1") for i, kind, _ in items]
    entries += [infe(item, b"grid") for item, _ in derived]
    iinf = full(b"iinf", 0, 0, struct.pack(">H", len(entries)) + b"".join(entries))
    iref = b"".join(
        box(kind, struct.pack(f">HH{len(to)}H", source, len(to), *to))
        for kind, source, to in references
    )
    ipma = struct.pack(">I", len(own))
    for item, indexes in sorted(own.items()):
        ipma += struct.pack(">HB", item, len(indexes)) + bytes(indexes)
    iprp = box(b"iprp", box(b"ipco", b"".join(properties)) + full(b"ipma", 0, 0, ipma))

    def meta(start):
        locations = struct.pack(">BBH", 0x44, 0, len(entries))
        for item, _, data in items:
            locations += struct.pack(">HHHHII", item, 0, 0, 1, start, len(data))
            start += len(data)
        offset = 0
        for item, data in derived:
            locations += struct.pack(">HHHHII", item, 1, 0, 1, offset, len(data))
            offset += len(data)
        return full(
            b"meta",
            0,
            0,
            full(b"hdlr", 0, 0, b"\0" * 4 + b"pict" + b"\0" * 13)
            + full(b"pitm", 0, 0, struct.pack(">H", primary))
            + full(b"iloc", 1, 0, locations)
            + iinf
            + full(b"iref", 0, 0, iref)
            + iprp
            + (box(b"idat", b"".join(data for _, data in derived)) if derived else b""),
        )

    head = box(b"ftyp", b"heic" + b"\0\0\0\0" + b"mif1heic")
    start = len(head) + len(meta(0)) + 8
    return head + meta(start) + box(b"mdat", b"".join(data for _, _, data in items))


def ispe(width, height):
    return full(b"ispe", 0, 0, struct.pack(">II", width, height))


ESSENTIAL = 0x80


def tiled(
    tiles,
    thumb,
    transforms=(),
    orientation=None,
    size=(WIDTH, HEIGHT),
    columns=COLUMNS,
    drop=0,
    before=(),
    backwards=False,
):
    """Tiles, the grid made of them, a thumbnail and perhaps Exif. `transforms`
    are the grid's, in their order; `drop` leaves out as many tiles of the grid.
    The tiles `before` are stored first and make a row of a second picture, like
    the brightness (gain) map of an iPhone photo. `backwards` stores the last
    tile of the grid first."""
    count, skip = len(tiles), len(before)
    # The items of the tiles, in the order of the grid.
    ids = list(range(skip + 1, skip + count + 1))
    if backwards:
        ids.reverse()
    grid_id, thumb_id, exif_id, map_id = range(skip + count + 1, skip + count + 5)
    grid = struct.pack(">BBBBHH", 0, 0, count // columns - 1, columns - 1, *size)
    grids = [(grid_id, grid)]
    items = [(i + 1, b"hvc1", data) for i, (_, data) in enumerate(before)]
    items += sorted((i, b"hvc1", data) for i, (_, data) in zip(ids, tiles))
    items.append((thumb_id, b"hvc1", thumb[1]))
    references = [
        (b"dimg", grid_id, ids[: count - drop]),
        (b"thmb", thumb_id, [grid_id]),
    ]
    if orientation:
        items.append((exif_id, b"Exif", exif(orientation)))
        references.append((b"cdsc", exif_id, [grid_id]))
    properties = [box(b"hvcC", tiles[0][0]), ispe(TILE, TILE), ispe(*size)]
    properties += [box(b"hvcC", thumb[0]), ispe(64, 48), *transforms]
    turned = [ESSENTIAL | (6 + k) for k in range(len(transforms))]
    own = {i: [ESSENTIAL | 1, 2] for i in ids}
    own[grid_id] = [3, *turned]
    own[thumb_id] = [ESSENTIAL | 4, 5, *turned]
    if before:
        map_size = (TILE * skip, TILE)
        grids.append((map_id, struct.pack(">BBBBHH", 0, 0, 0, skip - 1, *map_size)))
        references += [
            (b"dimg", map_id, list(range(1, skip + 1))),
            (b"auxl", map_id, [grid_id]),
        ]
        first = len(properties) + 1
        kind = b"urn:com:apple:photo:2020:aux:hdrgainmap\0"
        properties += [box(b"hvcC", before[0][0]), ispe(*map_size), full(b"auxC", 0, 0, kind)]
        own.update({i: [ESSENTIAL | first, 2] for i in range(1, skip + 1)})
        own[map_id] = [first + 1, ESSENTIAL | (first + 2), *turned]
    return container(grid_id, items, grids, references, properties, own)


def single(whole, transforms=()):
    """One picture that is not cut into tiles."""
    properties = [box(b"hvcC", whole[0]), ispe(WIDTH, HEIGHT), *transforms]
    own = {1: [ESSENTIAL | 1, 2] + [ESSENTIAL | (3 + k) for k in range(len(transforms))]}
    return container(1, [(1, b"hvc1", whole[1])], [], [], properties, own)


def irot(quarters):
    """Turned by this many quarters counter-clockwise."""
    return box(b"irot", bytes([quarters]))


def imir(axis):
    """0 exchanges top and bottom, 1 left and right."""
    return box(b"imir", bytes([axis]))


def main(folder):
    folder.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        parts = [
            f"{picture()},crop={TILE}:{TILE}:{x * TILE}:{y * TILE}"
            for y in range(ROWS)
            for x in range(COLUMNS)
        ]
        tiles = [encode(part, work) for part in parts]
        tiles709 = [encode(part, work, "bt709") for part in parts]
        thumb = encode("color=gray:size=64x48", work)
        gray = encode(f"color=gray:size={TILE}x{TILE}", work)
        whole = encode(f"{picture()},crop={WIDTH}:{HEIGHT}:0:0", work)
    if len({config for config, _ in tiles}) != 1:
        raise ValueError("the tiles have different decoder configurations")
    files = {
        "tiled": tiled(tiles, thumb),
        # Another YUV matrix than JPEG's.
        "tiled-bt709": tiled(tiles709, thumb),
        # Portrait, as an iPhone stores it: turned clockwise, also said by Exif.
        "tiled-rotated": tiled(tiles, thumb, [irot(3)], orientation=6),
        # The same two changes, whose order matters.
        "tiled-rotated-mirrored": tiled(tiles, thumb, [irot(1), imir(1)]),
        "tiled-mirrored-rotated": tiled(tiles, thumb, [imir(1), irot(1)]),
        "tiled-odd-size": tiled(tiles, thumb, [imir(0)], size=(143, 99)),
        # The numbers of the streams are not the places of the tiles.
        "tiled-other-first": tiled(tiles, thumb, [irot(3)], before=[gray, gray]),
        "tiled-backwards": tiled(tiles, thumb, [irot(3)], backwards=True),
        "single-rotated": single(whole, [irot(3)]),
        # Broken: must be refused, not shown in part.
        "broken-tile-missing": tiled(tiles, thumb, drop=1),
        "broken-too-large": tiled(tiles, thumb, size=(250, 100)),
    }
    for name, data in files.items():
        (folder / f"{name}.heic").write_bytes(data)


if __name__ == "__main__":
    main(Path(sys.argv[1]))
