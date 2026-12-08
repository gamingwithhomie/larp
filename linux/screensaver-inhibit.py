#!/usr/bin/env python3
# Holds an idle inhibitor through org.freedesktop.ScreenSaver (the freedesktop
# idle-inhibit spec) while a command runs, as gnome-session-inhibit and
# kde-inhibit do on GNOME and KDE. linux/common.sh uses it on desktops whose
# idle daemon reads only this interface, such as COSMIC's cosmic-idle.
#
#   screensaver-inhibit.py <reason> <command> [args...]
#
# The desktop drops an inhibitor when the D-Bus connection that asked for it
# closes, so it can never outlive this process; a short-lived `gdbus call` or
# `busctl call` would lose it at once. Exits with the command's status, with 1
# before starting the command when PyGObject, the session bus or the
# ScreenSaver service is missing, and with 128 + the signal on SIGTERM, SIGINT
# or SIGHUP (the command is then ended too).
import signal
import subprocess
import sys

NAME = "org.freedesktop.ScreenSaver"
PATH = "/org/freedesktop/ScreenSaver"


def main():
    if len(sys.argv) < 3:
        print("usage: screensaver-inhibit.py <reason> <command> [args...]", file=sys.stderr)
        return 2
    reason, command = sys.argv[1], sys.argv[2:]
    try:
        from gi.repository import Gio, GLib
    except ImportError as e:
        print(f"screensaver-inhibit: PyGObject is missing ({e})", file=sys.stderr)
        return 1
    try:
        bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        (cookie,) = bus.call_sync(
            NAME, PATH, NAME, "Inhibit", GLib.Variant("(ss)", ("larp", reason)),
            GLib.VariantType("(u)"), Gio.DBusCallFlags.NONE, 5000, None).unpack()
    except GLib.Error as e:
        print(f"screensaver-inhibit: {e.message}", file=sys.stderr)
        return 1

    def stop(signum, _frame):
        raise SystemExit(128 + signum)

    for s in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(s, stop)
    try:
        # subprocess.call kills the command if a signal ends the wait.
        return subprocess.call(command)
    finally:
        try:
            bus.call_sync(NAME, PATH, NAME, "UnInhibit", GLib.Variant("(u)", (cookie,)),
                          None, Gio.DBusCallFlags.NONE, 1000, None)
        except GLib.Error:
            pass


if __name__ == "__main__":
    sys.exit(main())
