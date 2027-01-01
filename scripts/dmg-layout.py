"""Writes the DMG window's layout, a .DS_Store, for Finder: its size, its background and where the icons are.

Kept in the repo, so that a release needs neither Finder nor the two libraries this does. Run it with
`just dmg-window`.

usage: dmg-layout.py <volume name> <background's file name> <out>
"""

import struct
import sys
from datetime import datetime
from pathlib import Path

from ds_store import DSStore
from mac_alias import (
    ALIAS_EJECTABLE_DISK,
    ALIAS_HFS_VOLUME_SIGNATURE,
    ALIAS_KIND_FILE,
    Alias,
    Bookmark,
    Data,
    TargetInfo,
    VolumeInfo,
    kBookmarkFileProperties,
    kBookmarkPath,
    kBookmarkVolumeName,
    kBookmarkVolumePath,
)
from mac_alias.utils import utc

# Points. The size and the icons' height agree with make-dmg-background.swift.
WINDOW = (640, 400)
# It is 32 on macOS 27, which hides the background's last 4. Where it is less, 32 would leave a blank strip.
TITLE_BAR = 28
ICON = 128
ICONS = {"app": (170, 130), "Applications": (470, 130)}


# Where release.sh puts the background in the DMG.
FOLDER = ".background"


def find_background(volume: str, name: str) -> tuple:
    """How Finder finds the background, by the names of volume and file: a bookmark, and an alias for older macOS.

    Written by hand, as macOS would put in the path of this Mac's disk image, home folder included.
    """
    mount = f"/Volumes/{volume}"
    # The first says it's a file, the second which of the flags count.
    properties = Data(struct.pack("<QQQ", 1, 15, 0))
    bookmark = Bookmark(
        [
            (
                1,
                {
                    kBookmarkPath: ["Volumes", volume, FOLDER, name],
                    kBookmarkFileProperties: properties,
                    kBookmarkVolumePath: mount,
                    kBookmarkVolumeName: volume,
                },
            )
        ]
    )
    # Every DMG has other dates and file numbers, so these match none.
    date, no_id, number = datetime(2027, 1, 1, tzinfo=utc), b"\0\0\0\0", 0
    alias = Alias(
        volume=VolumeInfo(
            volume, date, ALIAS_HFS_VOLUME_SIGNATURE, ALIAS_EJECTABLE_DISK, 0, b"\0\0", posix_path=mount
        ),
        target=TargetInfo(
            ALIAS_KIND_FILE,
            name,
            number,
            number,
            date,
            no_id,
            no_id,
            folder_name=FOLDER,
            carbon_path=f"{volume}:{FOLDER}:\0{name}",
            posix_path=f"/{FOLDER}/{name}",
        ),
    )
    return alias, bookmark


def main() -> None:
    volume, background, out = sys.argv[1], sys.argv[2], Path(sys.argv[3])
    alias, bookmark = find_background(volume, background)
    out.unlink(missing_ok=True)
    with DSStore.open(str(out), "w+") as store:
        store["."]["bwsp"] = {
            "WindowBounds": f"{{{{200, 200}}, {{{WINDOW[0]}, {WINDOW[1] + TITLE_BAR}}}}}",
            "ContainerShowSidebar": False,
            "ShowPathbar": False,
            "ShowSidebar": False,
            "ShowStatusBar": False,
            "ShowTabView": False,
            "ShowToolbar": False,
        }
        store["."]["icvp"] = {
            "viewOptionsVersion": 1,
            "backgroundType": 2,
            "backgroundImageAlias": alias.to_bytes(),
            "backgroundColorRed": 1.0,
            "backgroundColorGreen": 1.0,
            "backgroundColorBlue": 1.0,
            "arrangeBy": "none",
            "gridOffsetX": 0.0,
            "gridOffsetY": 0.0,
            "gridSpacing": 100.0,
            "iconSize": float(ICON),
            "labelOnBottom": True,
            "showIconPreview": False,
            "showItemInfo": False,
            "textSize": 13.0,
        }
        # macOS 27 reads only this one.
        store["."]["pBBk"] = bookmark
        store["."]["vSrn"] = ("long", 1)
        for name, place in ICONS.items():
            store[f"{volume}.app" if name == "app" else name]["Iloc"] = place
    print(f"wrote {out}")


main()
