from pathlib import Path
import io
import sys

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets"
TOOLS_ROOT = ROOT / ".build" / "icon-tools"

sys.path.insert(0, str(TOOLS_ROOT))

import resvg_py
from PIL import Image

svg = (ASSETS / "app-icon.svg").read_text(encoding="utf-8")

icon_png = resvg_py.svg_to_bytes(svg_string=svg, width=512, height=512)
(ASSETS / "app-icon.png").write_bytes(icon_png)
(ASSETS / "app-icon-256.png").write_bytes(
    resvg_py.svg_to_bytes(svg_string=svg, width=256, height=256)
)

icon = Image.open(io.BytesIO(icon_png)).convert("RGBA")
icon.save(
    ASSETS / "app-icon.ico",
    format="ICO",
    sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
)

print("Rendered app-icon.png, app-icon-256.png, and app-icon.ico")
