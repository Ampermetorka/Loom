import os
import subprocess
import sys
import time
from pathlib import Path

import dbus

SHELL = "org.gnome.Shell"
NAME = "org.example.Search"
BUSY = "org.example.Occupied"
PATH = "/org/example/Search"
INTERFACE = "org.gnome.Shell.SearchProvider2"


def provider(bus):
    return dbus.Interface(bus.get_object(NAME, PATH), INTERFACE)


def rejected(call, *args, reason="AccessDenied"):
    try:
        call(*args)
    except dbus.DBusException as error:
        if reason == "InvalidArgs" and error.get_dbus_name() == "org.freedesktop.zbus.Error":
            assert "Invalid search arguments" in str(error), error
        else:
            assert error.get_dbus_name() == f"org.freedesktop.DBus.Error.{reason}", error
    else:
        raise AssertionError(f"Expected {reason}")


def wait_for_owner(bus, present):
    deadline = time.monotonic() + 5
    while bus.name_has_owner(NAME) != present:
        assert time.monotonic() < deadline, f"expected {NAME} present={present}"
        time.sleep(0.01)


if not os.environ.get("LOOM_SEARCH_SESSION"):
    config = Path(__file__).with_name("session.conf")
    command = ["dbus-run-session", f"--config-file={config}", "--", sys.executable, "-B", __file__, *sys.argv[1:]]
    sys.exit(subprocess.run(command, env=dict(os.environ, LOOM_SEARCH_SESSION="1")).returncode)

bus = dbus.SessionBus()
if sys.argv[1] == "disabled":
    wait_for_owner(bus, False)
    sys.exit(0)
if sys.argv[1] not in ("search", "empty", "stale"):
    flags = dbus.bus.NAME_FLAG_DO_NOT_QUEUE | dbus.bus.NAME_FLAG_ALLOW_REPLACEMENT
    assert bus.request_name(BUSY, flags) == dbus.bus.REQUEST_NAME_REPLY_PRIMARY_OWNER
    env = dict(os.environ, LOOM_SEARCH_SMOKE=os.path.abspath(__file__))
    result = subprocess.run(sys.argv[1:], env=env)
    assert bus.get_name_owner(BUSY) == bus.get_unique_name()
    sys.exit(result.returncode)

wait_for_owner(bus, True)
flags = dbus.bus.NAME_FLAG_DO_NOT_QUEUE | dbus.bus.NAME_FLAG_REPLACE_EXISTING
assert bus.request_name(NAME, flags) == dbus.bus.REQUEST_NAME_REPLY_EXISTS
search = provider(bus)
rejected(search.GetInitialResultSet, ["ali"])
bus.request_name(SHELL, dbus.bus.NAME_FLAG_DO_NOT_QUEUE)
if sys.argv[1] == "stale":
    assert search.GetInitialResultSet(["bob"]) == ["2"]
    search.ActivateResult("2", ["bob"], 987)
    sys.exit(0)
if sys.argv[1] == "empty":
    assert search.GetInitialResultSet(["bob"]) == []
    assert search.GetResultMetas(["1", "2"]) == []
    sys.exit(0)
assert search.GetInitialResultSet(["ali"]) == ["1"]
replacement = dbus.SessionBus(private=True)
other = provider(replacement)
rejected(other.GetInitialResultSet, ["ali"])
bus.release_name(SHELL)
replacement.request_name(SHELL, dbus.bus.NAME_FLAG_DO_NOT_QUEUE)
rejected(search.GetInitialResultSet, ["ali"])
assert other.GetInitialResultSet(["ali"]) == ["1"]
assert other.GetSubsearchResultSet(["1"], ["alice"]) == ["1"]
assert other.GetSubsearchResultSet(["1"], ["alix"]) == []
meta = other.GetResultMetas(["2"])[0]
assert meta["name"] == "Bob" and "icon-data" not in meta
assert len(meta["description"]) == 4096
rejected(search.GetSubsearchResultSet, ["1"], ["alice"])
rejected(search.GetResultMetas, ["1"])
metas = other.GetResultMetas(["1"])
assert metas.signature == "a{sv}" and len(metas) == 1
meta = metas[0]
assert (meta["id"], meta["name"], meta["description"]) == ("1", "Alice", "Friend")
width, height, stride, alpha, bits, channels, pixels = meta["icon-data"]
assert all(isinstance(v, dbus.Int32) for v in (width, height, stride, bits, channels))
assert isinstance(alpha, dbus.Boolean) and pixels.signature == "y"
assert (width, height, stride, alpha, bits, channels, list(pixels)) == (1, 1, 4, True, 8, 4, [1, 2, 3, 255])
def icon(id):
    value = other.GetResultMetas([id])[0]["icon-data"]
    return tuple(value[:6]) + (list(value[6]),)

assert icon("thumb-p3") == (2, 1, 8, True, 8, 4, [44, 132, 202, 255, 32, 129, 197, 144])
assert icon("thumb-h")[:3] == (2, 1, 8)
assert icon("thumb-v")[:3] == (1, 2, 4)
assert icon("thumb-large") == (64, 32, 256, True, 8, 4, [255] * (64 * 32 * 4))
assert icon("thumb-rgba") == (3, 1, 12, True, 8, 4, [255, 0, 0, 255, 128, 64, 0, 128, 0, 0, 0, 0])
for _ in range(2):
    assert [list(meta["icon-data"][6]) for meta in other.GetResultMetas(["thumb-count-a", "thumb-count-b"])] == [[1, 2, 3, 255]] * 2
assert other.GetSubsearchResultSet([], ["thumbnail"]) == ["thumb-count-a", "thumb-count-b", "thumb-h", "thumb-large", "thumb-p3", "thumb-rgba", "thumb-v"]

rejected(search.LaunchSearch, ["ali"], 1)
rejected(search.ActivateResult, "1", ["ali"], 1)
rejected(other.GetInitialResultSet, ["a"] * 33, reason="InvalidArgs")
rejected(other.GetSubsearchResultSet, ["1"] * 101, ["a"], reason="InvalidArgs")
rejected(other.GetResultMetas, ["1"] * 101, reason="InvalidArgs")
rejected(other.ActivateResult, "1" * 1025, ["a"], 0, reason="InvalidArgs")
rejected(other.LaunchSearch, ["a" * 512, "a" * 513], 0, reason="InvalidArgs")
other.ActivateResult("1", ["ali", "fr"], 123)
deadline = time.monotonic() + 5
while other.GetResultMetas(["1"]):
    assert time.monotonic() < deadline, "activated entry was not hidden"
    time.sleep(0.01)
assert other.GetSubsearchResultSet(["1"], ["alice"]) == []
assert [meta["id"] for meta in other.GetResultMetas(["1", "2"])] == ["2"]
other.ActivateResult("1", ["alice"], 456)
other.LaunchSearch(["work", "group"], 789)
