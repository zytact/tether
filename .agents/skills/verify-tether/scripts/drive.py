#!/usr/bin/env python3
"""Drive the running preview's window through its accessibility tree and real X11 input.

drive.py snapshot                     print the accessibility tree of the rows in view
drive.py wait-hidden TEXT             wait up to 35 seconds for exact text to disappear
drive.py click ROLE NAME              click an element, scrolling it into view first
drive.py scroll up|down               scroll the window to its top or bottom
drive.py hover ROLE NAME              rest the pointer on an element's center
drive.py press ROLE NAME KEY...       focus an element and press keys, such as Left
drive.py fill NAME VALUE              type into a number field and commit it with Enter
drive.py select NAME OPTION           pick an option in a select
drive.py resize WIDTH HEIGHT          resize the window, to show rows below the fold
drive.py screenshot DIR [NAME]        save the window as DIR/NAME.png
drive.py close                        close the window, as its title bar button would
"""
import ctypes as c
import os
import subprocess
import sys
import time
from pathlib import Path

RUN = Path("/tmp/tether-verify")
os.environ["DISPLAY"] = DISPLAY = (RUN / "run.display").read_text().strip()
PID = int((RUN / "run.pid").read_text())

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

X = c.CDLL("libX11.so.6")
XT = c.CDLL("libXtst.so.6")
P, W = c.c_void_p, c.c_ulong
X.XOpenDisplay.restype = P
X.XDefaultRootWindow.argtypes, X.XDefaultRootWindow.restype = [P], W
X.XInternAtom.argtypes, X.XInternAtom.restype = [P, c.c_char_p, c.c_int], W
X.XStringToKeysym.restype = W
X.XKeysymToKeycode.argtypes, X.XKeysymToKeycode.restype = [P, W], c.c_ubyte
X.XQueryTree.argtypes = [P, W, c.POINTER(W), c.POINTER(W), c.POINTER(c.POINTER(W)), c.POINTER(c.c_uint)]
X.XGetGeometry.argtypes = [P, W, c.POINTER(W)] + [c.POINTER(c.c_int)] * 2 + [c.POINTER(c.c_uint)] * 4
X.XSetInputFocus.argtypes = [P, W, c.c_int, W]
X.XResizeWindow.argtypes = [P, W, c.c_uint, c.c_uint]
X.XSendEvent.argtypes = [P, W, c.c_int, c.c_long, P]
X.XSync.argtypes = [P, c.c_int]
XT.XTestFakeMotionEvent.argtypes = [P, c.c_int, c.c_int, c.c_int, W]
XT.XTestFakeButtonEvent.argtypes = [P, c.c_uint, c.c_int, W]
XT.XTestFakeKeyEvent.argtypes = [P, c.c_uint, c.c_int, W]
display = X.XOpenDisplay(DISPLAY.encode())

ROLES = {
    "push button": "button", "button": "button", "toggle button": "switch", "switch": "switch", "check box": "checkbox",
    "spin button": "spinbutton", "combo box": "combobox", "image": "img", "label": "text", "static": "text",
    "progress bar": "progressbar", "list item": "option",
}


class Attributes(c.Structure):
    _fields_ = [("position", c.c_int * 2), ("size", c.c_int * 2), ("border_and_depth", c.c_int * 2), ("visual", P), ("root", W),
                ("kind_and_gravity", c.c_int * 4), ("planes_and_pixel", W * 2), ("save_under", c.c_int), ("colormap", W),
                ("map_installed", c.c_int), ("map_state", c.c_int), ("rest", c.c_byte * 256)]


X.XGetWindowAttributes.argtypes = [P, W, c.POINTER(Attributes)]


def is_app_window(window):
    attributes = Attributes()
    X.XGetWindowAttributes(display, window, attributes)
    viewable = 2
    return attributes.map_state == viewable and attributes.size[0] >= 300 and attributes.size[1] >= 400


def geometry(window):
    root, x, y = W(), c.c_int(), c.c_int()
    width, height, border, depth = (c.c_uint() for _ in range(4))
    X.XGetGeometry(display, window, root, x, y, width, height, border, depth)
    return x.value, y.value, width.value, height.value


def window():
    root, parent, children, count = W(), W(), c.POINTER(W)(), c.c_uint()
    X.XQueryTree(display, X.XDefaultRootWindow(display), root, parent, children, count)
    found = [children[i] for i in range(count.value) if is_app_window(children[i])]
    if not found:
        sys.exit("The preview has no open window. Open it from the tray or relaunch.")
    return found[-1]


def application():
    for _ in range(40):
        desktop = Atspi.get_desktop(0)
        for index in range(desktop.get_child_count()):
            app = desktop.get_child_at_index(index)
            try:
                if app and app.get_process_id() == PID and app.get_child_count():
                    return app
            except GLib.Error:
                continue
        time.sleep(0.1)
    sys.exit("The preview is not on the accessibility bus. Check that toolkit-accessibility is on.")


def walk(node, depth=0):
    node.clear_cache()
    yield depth, node
    for index in range(node.get_child_count()):
        child = node.get_child_at_index(index)
        if child:
            yield from walk(child, depth + 1)


def role(node):
    name = node.get_role_name()
    return ROLES.get(name, name)


def scroll(button, times):
    x, y, width, height = geometry(window())
    XT.XTestFakeMotionEvent(display, -1, x + width // 2, y + height // 2, 0)
    for _ in range(times):
        for down in (1, 0):
            XT.XTestFakeButtonEvent(display, button, down, 0)
    X.XSync(display, 0)
    time.sleep(0.2)


def find(wanted, name):
    up, down = 4, 5
    for attempt in range(30):
        for _, node in walk(application()):
            if role(node) == wanted and (node.get_name() or "").startswith(name) and center(node):
                return node
        if attempt == 0:
            scroll(up, 40)
        elif attempt > 1:
            scroll(down, 3)
    sys.exit(f'No {wanted} named "{name}".')


def describe(node):
    parts = [role(node)]
    if node.get_name():
        parts.append(f'"{node.get_name()}"')
    states = node.get_state_set()
    for state, label in ((Atspi.StateType.CHECKED, "checked"), (Atspi.StateType.PRESSED, "checked"), (Atspi.StateType.FOCUSED, "focused"), (Atspi.StateType.EXPANDED, "expanded")):
        if states.contains(state):
            parts.append(f"[{label}]")
    if role(node) in ("button", "switch") and not states.contains(Atspi.StateType.ENABLED):
        parts.append("[disabled]")
    for read in (lambda: node.get_text_iface() and Atspi.Text.get_text(node, 0, -1), lambda: node.get_value_iface() and f"{Atspi.Value.get_current_value(node):g}"):
        try:
            value = read()
        except GLib.Error:
            continue
        if value and value != node.get_name():
            parts.append(f"= {value}")
            break
    return " ".join(parts)


def center(node):
    area = node.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
    x, y, width, height = geometry(window())
    at = area.x + area.width // 2, area.y + area.height // 2
    if not (0 <= at[0] < width and 0 <= at[1] < height):
        return None
    return x + at[0], y + at[1]


def point_at(node):
    X.XSetInputFocus(display, window(), 1, 0)
    X.XSync(display, 0)
    at = center(node)
    if at is None:
        sys.exit(f"{describe(node)} moved out of view.")
    XT.XTestFakeMotionEvent(display, -1, *at, 0)
    X.XSync(display, 0)
    time.sleep(0.1)


def click(node):
    point_at(node)
    for down in (1, 0):
        XT.XTestFakeButtonEvent(display, 1, down, 0)
        X.XSync(display, 0)
        time.sleep(0.05)
    time.sleep(0.2)


def key(name, *modifiers):
    codes = [X.XKeysymToKeycode(display, X.XStringToKeysym(part.encode())) for part in (*modifiers, name)]
    for code in codes:
        XT.XTestFakeKeyEvent(display, code, 1, 0)
    for code in reversed(codes):
        XT.XTestFakeKeyEvent(display, code, 0, 0)
    X.XSync(display, 0)
    time.sleep(0.03)


class ClientMessage(c.Structure):
    _fields_ = [("type", c.c_int), ("serial", W), ("send_event", c.c_int), ("display", P), ("window", W),
                ("message_type", W), ("format", c.c_int), ("data", c.c_long * 5), ("padding", c.c_long * 24)]


def close():
    target = window()
    event = ClientMessage(type=33, window=target, message_type=X.XInternAtom(display, b"WM_PROTOCOLS", 0), format=32)
    event.data[0] = X.XInternAtom(display, b"WM_DELETE_WINDOW", 0)
    X.XSendEvent(display, target, 0, 0, c.byref(event))
    X.XSync(display, 0)
    time.sleep(0.3)


def main(command, *args):
    if command == "snapshot":
        window()
        for depth, node in walk(application()):
            print("  " * depth + "- " + describe(node))
    elif command == "wait-hidden":
        deadline = time.monotonic() + 35
        while any(node.get_name() == args[0] for _, node in walk(application())):
            if time.monotonic() > deadline:
                sys.exit(f'"{args[0]}" is still visible.')
            time.sleep(0.1)
        print(f'HIDDEN "{args[0]}"')
    elif command == "click":
        click(find(*args))
        print(f'CLICKED {args[0]} "{args[1]}"')
    elif command == "scroll":
        scroll({"up": 4, "down": 5}[args[0]], 40)
        print(f"SCROLLED {args[0]}")
    elif command == "hover":
        point_at(find(*args))
        print(f'HOVERED {args[0]} "{args[1]}"')
    elif command == "press":
        node = find(*args[:2])
        X.XSetInputFocus(display, window(), 1, 0)
        X.XSync(display, 0)
        node.get_component_iface().grab_focus()
        time.sleep(0.2)
        for name in args[2:]:
            key(name)
        time.sleep(0.1)
        print(f'PRESSED {" ".join(args[2:])} on {args[0]} "{args[1]}"')
    elif command == "fill":
        click(find("spinbutton", args[0]))
        key("a", "Control_L")
        for character in args[1]:
            key({"-": "minus", ".": "period"}.get(character, character))
        key("Return")
        time.sleep(0.2)
        print(f'FILLED "{args[0]}" with {args[1]}')
    elif command == "select":
        click(find("combobox", args[0]))
        time.sleep(0.2)
        click(find("option", args[1]))
        print(f'SELECTED "{args[1]}" in "{args[0]}"')
    elif command == "resize":
        X.XResizeWindow(display, window(), int(args[0]), int(args[1]))
        X.XSync(display, 0)
        time.sleep(0.4)
        print(f"RESIZED to {args[0]}x{args[1]}")
    elif command == "screenshot":
        path = Path(args[0]) / f"{args[1] if len(args) > 1 else 'screenshot'}.png"
        x, y, width, height = geometry(window())
        subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "x11grab", "-draw_mouse", "0", "-video_size", f"{width}x{height}",
                        "-i", f"{DISPLAY}+{x},{y}", "-frames:v", "1", path], check=True, stdin=subprocess.DEVNULL)
        print(f"SCREENSHOT: {path}")
    elif command == "close":
        close()
        print("CLOSED the window")
    else:
        sys.exit(__doc__)


if len(sys.argv) < 2:
    sys.exit(__doc__)
main(*sys.argv[1:])
