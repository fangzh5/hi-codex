"""Regenerate embedded alpha masks and Windows icons with PyMuPDF and Pillow."""
from pathlib import Path

import pymupdf
from PIL import Image

root = Path(__file__).resolve().parents[1] / "assets"
icons = root / "icons"


def mask(name, size):
    svg = (icons / f"toolbar-{name}.svg").read_bytes().replace(b"currentColor", b"#000000")
    with pymupdf.open(stream=svg, filetype="svg") as doc:
        scale = size / 24
        pix = doc[0].get_pixmap(matrix=pymupdf.Matrix(scale, scale), alpha=True)
        return Image.frombytes("RGBA", (size, size), pix.samples).getchannel("A")


for path in icons.glob("toolbar-*.svg"):
    name = path.stem.removeprefix("toolbar-")
    path.with_suffix(".alpha").write_bytes(mask(name, 144).tobytes())

logo = Image.new("RGBA", (768, 768), "#076c58")
logo.putalpha(mask("tile", 768))
logo.paste("white", (120, 120, 648, 648), mask("terminal", 528))
logo.save(icons / "hicodex.ico", sizes=[(s, s) for s in (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)])
