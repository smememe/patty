"""Writes DS_Store beside this file: how the window of the .dmg looks when it is opened.

Only needed when the picture's size or the places change (background.png itself can just be replaced):
  python3 -m venv /tmp/v && /tmp/v/bin/pip install ds_store mac_alias && /tmp/v/bin/python src-tauri/dmg/make-layout.py
"""
import os
import pathlib
import subprocess
import sys
import tempfile

from ds_store import DSStore
from mac_alias import Alias

HERE = pathlib.Path(__file__).parent
VOLUME = pathlib.Path("/Volumes/Patty")
# In points: the picture is twice as large. The icons are level with the arrow.
SIZE = (660, 400)
TITLE_BAR = 28
PLACES = {"Patty.app": (180, 196), "Applications": (480, 196)}

if VOLUME.exists():
    sys.exit(f"{VOLUME} is in use. Eject it first.")
with tempfile.TemporaryDirectory() as work:
    files = pathlib.Path(work, "files")
    (files / ".background").mkdir(parents=True)
    (files / ".background/background.png").write_bytes((HERE / "background.png").read_bytes())
    image = os.path.join(work, "layout.dmg")
    subprocess.run(["hdiutil", "create", "-quiet", "-volname", "Patty", "-srcfolder", files,
                    "-fs", "HFS+", "-format", "UDRW", image], check=True)
    subprocess.run(["hdiutil", "attach", image, "-quiet", "-nobrowse", "-noautoopen"], check=True)
    try:
        store = VOLUME / ".DS_Store"
        with DSStore.open(str(store), "w+") as d:
            d["."]["vSrn"] = ("long", 1)
            d["."]["bwsp"] = {
                "WindowBounds": "{{240, 240}, {%d, %d}}" % (SIZE[0], SIZE[1] + TITLE_BAR),
                "ShowToolbar": False, "ShowSidebar": False, "ShowStatusBar": False,
                "ShowPathbar": False, "ShowTabView": False, "ContainerShowSidebar": False,
                "SidebarWidth": 0,
            }
            d["."]["icvp"] = {
                "viewOptionsVersion": 1, "backgroundType": 2,
                "backgroundImageAlias": Alias.for_file(str(VOLUME / ".background/background.png")).to_bytes(),
                "backgroundColorRed": 1.0, "backgroundColorGreen": 1.0, "backgroundColorBlue": 1.0,
                "iconSize": 128.0, "textSize": 13.0, "labelOnBottom": True, "arrangeBy": "none",
                "gridSpacing": 100.0, "gridOffsetX": 0.0, "gridOffsetY": 0.0,
                "showIconPreview": True, "showItemInfo": False,
            }
            d["."]["icvl"] = ("type", b"icnv")
            for name, place in PLACES.items():
                d[name]["Iloc"] = place
        (HERE / "DS_Store").write_bytes(store.read_bytes())
    finally:
        subprocess.run(["hdiutil", "detach", VOLUME, "-quiet"], check=True)
