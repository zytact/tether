#!/usr/bin/env python3
"""Read or click the running preview's tray menu, which it publishes on the session bus as a StatusNotifierItem.

tray.py layout            print each item as ID<TAB>enabled<TAB>label
tray.py click LABEL       click the item with exactly this label
tray.py activate          left-click the icon
tray.py icon DIR [NAME]   save the icon as DIR/NAME.png (default tray-icon) and print the tooltip
"""
import struct
import sys
import zlib
from pathlib import Path

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

ITEM = "org.kde.StatusNotifierItem"
MENU = "com.canonical.dbusmenu"
name = f"{ITEM}-{Path('/tmp/tether-verify/run.pid').read_text().strip()}-1"
bus = Gio.bus_get_sync(Gio.BusType.SESSION)


def call(path, interface, method, signature, *args):
    return bus.call_sync(name, path, interface, method, GLib.Variant(signature, args), None, 0, 5000).unpack()


def item(prop):
    return call("/StatusNotifierItem", "org.freedesktop.DBus.Properties", "Get", "(ss)", ITEM, prop)[0]


def layout():
    menu = item("Menu")
    _, (_, _, children) = call(menu, MENU, "GetLayout", "(iias)", 0, -1, [])
    return menu, [(id, props.get("enabled", True), props.get("label", "---")) for id, props, _ in children]


def png(width, height, argb):
    rows = b"".join(
        b"\0" + b"".join(argb[at + 1 : at + 4] + argb[at : at + 1] for at in range(y * width * 4, (y + 1) * width * 4, 4))
        for y in range(height)
    )
    chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def main(command, *args):
    if command == "layout":
        for id, enabled, label in layout()[1]:
            print(id, str(enabled).lower(), label, sep="\t")
    elif command == "click":
        menu, items = layout()
        id = next((id for id, _, label in items if label == args[0]), None)
        if id is None:
            sys.exit(f'No tray item labelled "{args[0]}".')
        call(menu, MENU, "Event", "(isvu)", id, "clicked", GLib.Variant("s", ""), 0)
        print(f'CLICKED tray "{args[0]}"')
    elif command == "activate":
        call("/StatusNotifierItem", ITEM, "Activate", "(ii)", 0, 0)
        print("ACTIVATED the tray icon")
    elif command == "icon":
        out = Path(args[0]) / f"{args[1] if len(args) > 1 else 'tray-icon'}.png"
        file = item("IconName")
        if file:
            image = Path(file).read_bytes()
            width, height = struct.unpack(">II", image[16:24])
            out.write_bytes(image)
        else:
            width, height, pixels = item("IconPixmap")[0]
            out.write_bytes(png(width, height, bytes(pixels)))
        print(f"ICON {out} {width}x{height} from {file or 'pixels'}")
        print("TOOLTIP", item("ToolTip")[2].replace("\n", " / "))
    else:
        sys.exit(__doc__)


if len(sys.argv) < 2:
    sys.exit(__doc__)
try:
    main(*sys.argv[1:])
except GLib.Error as error:
    sys.exit(f"The preview's tray item did not answer: {error.message}")
