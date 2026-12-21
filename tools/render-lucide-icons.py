from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
ICON_ROOT = ROOT / "assets" / "icons"
PNG_ROOT = ICON_ROOT / "png"
TOOLS_ROOT = ROOT / ".build" / "icon-tools"

sys.path.insert(0, str(TOOLS_ROOT))

import resvg_py

PNG_ROOT.mkdir(parents=True, exist_ok=True)

for svg_path in sorted(ICON_ROOT.glob("*.svg")):
    svg = svg_path.read_text(encoding="utf-8").replace("currentColor", "#ffffff")
    png = resvg_py.svg_to_bytes(svg_string=svg, width=96, height=96)
    (PNG_ROOT / f"{svg_path.stem}.png").write_bytes(png)
    print(f"Rendered {svg_path.stem}.png")
