"""Time the rendering of a plain-text fixture in a visible Windows editor."""

import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from threading import Event
import time

from PIL import Image
from windows_capture import WindowsCapture


MARKERS = ((3, 2, 1, 1, 5, 2, 2, 3, 4), (5, 1, 2, 3, 1, 2, 4, 1, 3))
RUN = re.compile(rb"\x01{4,}|\x00{4,}")
LIGHT = bytes(int(i >= 127) for i in range(256))
DARK = bytes(int(i < 127) for i in range(256))


def write_fixture(path):
    def marker(lengths):
        return "".join(("█" if i % 2 == 0 else " ") * width for i, width in enumerate(lengths))

    path.write_text(
        "\n".join([
            "Editor rendering benchmark",
            marker(MARKERS[0]),
            "",
            "This file opens in the editor at launch.",
            "Both patterns must be visible in the same frame.",
            "",
            "End of the sample:",
            marker(MARKERS[1]),
            "",
        ]),
        encoding="utf-8",
    )


def locate_markers(frame):
    width, height = frame.size
    pixels = frame.convert("L").tobytes()
    for palette in (LIGHT, DARK):
        rows = pixels.translate(palette)
        upper = []
        for y in range(0, height, 3):
            runs = list(RUN.finditer(rows[y * width:(y + 1) * width]))
            for i in range(len(runs) - len(MARKERS[0]) + 1):
                section = runs[i:i + len(MARKERS[0])]
                if section[0][0][0] != 1:
                    continue
                widths = [part.end() - part.start() for part in section]
                x = section[0].start()
                for marker_index, marker in enumerate(MARKERS):
                    cell = sum(widths) / sum(marker)
                    if not 5 <= cell <= 30:
                        continue
                    if not all(abs(size - units * cell) <= max(3, cell * 0.32) for size, units in zip(widths, marker)):
                        continue
                    if marker_index == 0:
                        upper.append((x, y))
                    elif any(abs(x - x1) <= 4 and 35 <= y - y1 <= 290 for x1, y1 in upper):
                        return True
    return False


def measure(start):
    user32 = ctypes.windll.user32
    visitor = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    user32.EnumWindows.argtypes = (visitor, wintypes.LPARAM)
    user32.IsWindowVisible.argtypes = (wintypes.HWND,)
    user32.GetWindowTextLengthW.argtypes = (wintypes.HWND,)
    user32.GetWindowThreadProcessId.argtypes = (wintypes.HWND, ctypes.POINTER(wintypes.DWORD))

    exe = start["exe"]
    env = {**os.environ, **start["env"]}
    begin = time.perf_counter()
    process = subprocess.Popen(f'"{exe}" {start["arguments"]}', env=env, stdout=subprocess.DEVNULL)
    handle = None

    @visitor
    def find_window(window, _):
        nonlocal handle
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(window, ctypes.byref(owner))
        if owner.value == process.pid and user32.IsWindowVisible(window) and user32.GetWindowTextLengthW(window):
            handle = window
            return False
        return True

    deadline = begin + 20
    try:
        while time.perf_counter() < deadline and process.poll() is None:
            user32.EnumWindows(find_window, 0)
            if handle is not None:
                break
            time.sleep(0.004)
        if handle is None:
            raise RuntimeError("The test window did not appear.")

        first_window = time.perf_counter()
        capture = WindowsCapture(window_hwnd=handle, cursor_capture=False, minimum_update_interval=16)
        done = Event()
        first_match = None
        result = None

        @capture.event
        def on_frame_arrived(frame, control):
            nonlocal first_match, result
            captured = time.perf_counter()
            cropped = frame.frame_buffer[:720, :1200]
            height, width = cropped.shape[:2]
            image = Image.frombytes("RGB", (width, height), cropped.tobytes(), "raw", "BGRX")
            if not locate_markers(image):
                first_match = None
            elif first_match is None:
                first_match = captured
            elif captured - first_match >= 0.10:
                result = {
                    "window_ms": round((first_window - begin) * 1000, 2),
                    "rendered_ms": round((first_match - begin) * 1000, 2),
                    "confirmed_ms": round((captured - begin) * 1000, 2),
                }
                done.set()
                control.stop()

        @capture.event
        def on_closed():
            done.set()

        session = capture.start_free_threaded()
        if not done.wait(max(0, deadline - time.perf_counter())):
            session.stop()
        else:
            session.wait()
        if result is None:
            raise RuntimeError("The editor did not show both rendered test patterns.")
        return result
    except BaseException:
        if process.poll() is None:
            process.terminate()
        raise


if __name__ == "__main__":
    if len(sys.argv) == 2:
        write_fixture(Path(sys.argv[1]))
    else:
        print(json.dumps(measure(json.load(sys.stdin))))
