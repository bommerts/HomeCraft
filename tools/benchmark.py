"""Compare release EXEs on a private Windows desktop. Requires 64-bit Python and pywin32."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import secrets
import statistics
import subprocess
import tempfile
import time

import win32api
import win32con as win
import win32event
import win32gui as ui
import win32process as proc
import win32service

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "native"
# Application command IDs shared by both editions.
SAVE, UNDO, REDO, DELETE, SELECT_ALL = 140, 144, 145, 149, 214
FIT, ZOOM_IN, ZOOM_OUT, PLAN, ORBIT, PNG, REOPEN = 157, 158, 159, 183, 184, 205, 4000
LEFT, RIGHT = 5156, 5157
TIMEOUT = 15000


def sample():
    plan = json.loads((ASSETS / "library.json").read_text("utf-8"))["templates"][4]["plan"]
    stock = json.loads((ASSETS / "stock.json").read_text("utf-8"))["items"]
    plan["ifcProjectId"] = "c82350bd-fce1-46d7-9e4d-a679630e6724"
    # Two-story house with furnishings and a row of trees, including the new models.
    ids = ["stock-co-404", "stock-bs0-015", "stock-co-030", "stock-co-067"]
    for i, key in enumerate(ids * 6 + ["stock-tr-002"] * 6):
        item = stock[key]
        shape = {k: item[k] for k in ("width", "depth", "height")}
        plan["objects"].append(dict(shape, id=f"bench{i}", catalogId=key, levelId="L1",
                                    x=34 + (i % 6) * 72, y=35 + (i // 6) * 80 if i < 24 else 465,
                                    angle=0, elevation=0))
    return json.dumps(plan, separators=(",", ":")).encode()


def send(hwnd, msg=win.WM_NULL, w=0, l=0):
    ok, result = ui.SendMessageTimeout(hwnd, msg, w, l, win.SMTO_ABORTIFHUNG | win.SMTO_BLOCK, TIMEOUT)
    if not ok:
        raise RuntimeError(f"Window {hwnd} stopped responding to message {msg}")
    return result


def canvas(main):
    child = 0
    while child := ui.FindWindowEx(main, child, "ArchitectCanvas", None):
        if ui.IsWindowVisible(child):
            return child
    raise RuntimeError("Active canvas missing")


def elapsed(start):
    return round((time.perf_counter() - start) * 1000, 3)


def check(test, message):
    if not test:
        raise RuntimeError(message)


def run(exe, desk, folder, data, keep):
    fixture = folder / "Bench.house"
    fixture.write_bytes(data)
    env = os.environ.copy()
    for key in ("LOCALAPPDATA", "APPDATA", "TEMP", "TMP"):
        env[key] = str(folder)
    info = proc.STARTUPINFO()
    info.lpDesktop = desk
    result = {}
    launched = time.perf_counter()
    process, thread, pid, _ = proc.CreateProcess(str(exe), subprocess.list2cmdline([str(exe), str(fixture)]),
                                                 None, None, False, 0, env, str(folder), info)
    thread.Close()

    def find(name, title):
        until = time.perf_counter() + TIMEOUT / 1000
        while time.perf_counter() < until:
            if win32event.WaitForSingleObject(process, 0) == win32event.WAIT_OBJECT_0:
                raise RuntimeError(f"Early exit {proc.GetExitCodeProcess(process):#x}")
            h = 0
            while h := ui.FindWindowEx(0, h, name, None):
                if (proc.GetWindowThreadProcessId(h)[1] == pid and ui.IsWindowVisible(h)
                        and title in ui.GetWindowText(h)):
                    return h
            time.sleep(.001)
        raise RuntimeError(f"Could not find {name} with title containing {title}")

    def command(cmd):
        send(main, win.WM_COMMAND, cmd)

    def draw(h):
        # Flush only pending invalidations, then wait for an in-flight paint.
        ui.UpdateWindow(h)
        send(h)

    def export(label):
        # Invoke the app's unmodified current-view PNG command after timed work.
        path = folder / (label + ".png")
        ui.PostMessage(main, win.WM_COMMAND, PNG, 0)
        dlg = find("#32770", "")
        edits = []

        def child(h, _):
            if ui.GetClassName(h) == "Edit" and ui.GetDlgCtrlID(h) in (1001, 1152):
                edits.append(h)

        deadline = time.perf_counter() + TIMEOUT / 1000
        while not edits and time.perf_counter() < deadline:
            time.sleep(.05)
            ui.EnumChildWindows(dlg, child, None)
        check(len(edits) == 1, "Could not find the Save As filename field")
        # The shell may still be setting the default name after creating the
        # edit control. Wait for it to accept the path before clicking Save.
        edit = edits[0]
        button = ui.GetDlgItem(dlg, win.IDOK)
        time.sleep(.25)
        expected = len(str(path).encode("utf-16-le")) // 2
        while time.perf_counter() < deadline:
            send(edit, win.WM_SETTEXT, 0, str(path))
            time.sleep(.1)
            if ui.IsWindowEnabled(button) and send(edit, win.WM_GETTEXTLENGTH) == expected:
                break
        else:
            raise RuntimeError(f"Save As did not accept {path.name}")
        ui.PostMessage(dlg, win.WM_COMMAND, win.IDOK, button)
        deadline = time.perf_counter() + 2 * TIMEOUT / 1000
        while time.perf_counter() < deadline:
            if path.is_file() and not ui.IsWindow(dlg) and ui.IsWindowEnabled(main):
                break
            time.sleep(.02)
        else:
            raise RuntimeError(f"Save As did not finish {path.name}, dialog open={ui.IsWindow(dlg)}")
        send(main)
        png = path.read_bytes()
        check(png.startswith(b"\x89PNG\r\n\x1a\n") and png[-8:-4] == b"IEND"
              and len(png) > 10000, "Missing, incomplete or blank PNG")
        result[label] = hashlib.sha256(png).hexdigest()
        if keep:
            (keep / path.name).write_bytes(png)

    try:
        main = find("OpenArchitect", "Bench")
        plan = canvas(main)
        draw(plan)
        result["start_ms"] = elapsed(launched)
        result["plan_size"] = ui.GetClientRect(plan)[2:]
        time.sleep(.5)
        usage = proc.GetProcessMemoryInfo(process)
        result["idle_ws"] = usage["WorkingSetSize"]
        result["idle_private"] = usage["PagefileUsage"]
        command(SAVE)
        before = json.loads(fixture.read_bytes())
        check(fixture.read_bytes() != data, "Plan was not saved")
        check(len(before["objects"]) == 30, "Stock objects missing")
        start = time.perf_counter()
        for _ in range(12):
            command(REOPEN)
            draw(plan)
        result["reopen_12_ms"] = elapsed(start)
        start = time.perf_counter()
        for _ in range(6):
            for cmd in (SELECT_ALL, DELETE, UNDO, REDO, UNDO):
                command(cmd)
                draw(plan)
                if cmd in (DELETE, REDO, UNDO):
                    check(("*" in ui.GetWindowText(main)) == (cmd != UNDO), "Edit or undo failed")
        result["edit_6_ms"] = elapsed(start)
        command(SAVE)
        saved = fixture.read_bytes()
        # Editing can change JSON key order while preserving the drawing.
        check(json.loads(saved) == before, "Saved plan changed after undo")
        result["saved"] = hashlib.sha256(saved).hexdigest()
        if keep:
            (keep / fixture.name).write_bytes(saved)
        start = time.perf_counter()
        for cmd in [ZOOM_IN, ZOOM_OUT] * 24:
            command(cmd)
            draw(plan)
        result["plan_48_ms"] = elapsed(start)
        command(FIT)
        draw(plan)
        start = time.perf_counter()
        command(ORBIT)
        gl = canvas(main)
        check(gl != plan, "3D view did not open")
        draw(gl)
        result["first_3d_ms"] = elapsed(start)
        result["gl_size"] = ui.GetClientRect(gl)[2:]
        modules = [Path(proc.GetModuleFileNameEx(process, m)).name.lower()
                   for m in proc.EnumProcessModules(process)]
        result["driver"] = sorted(m for m in modules if any(t in m for t in ("ogl", "opengl", "icd")))
        check("opengl32.dll" in result["driver"], "OpenGL module missing")
        start = time.perf_counter()
        for cmd in ([LEFT] * 12 + [RIGHT] * 12) * 3:
            command(cmd)
            draw(gl)
        result["orbit_72_ms"] = elapsed(start)
        result["total_ms"] = round(sum(v for k, v in result.items() if k.endswith("_ms")), 3)
        usage = proc.GetProcessMemoryInfo(process)
        result["peak_ws"] = usage["PeakWorkingSetSize"]
        result["peak_private"] = usage["PeakPagefileUsage"]
        export("orbit")
        command(PLAN)
        draw(plan)
        export("plan")
        usage = proc.GetProcessMemoryInfo(process)
        result["peak_with_exports_ws"] = usage["PeakWorkingSetSize"]
        result["peak_with_exports_private"] = usage["PeakPagefileUsage"]
        ui.PostMessage(main, win.WM_CLOSE, 0, 0)
        if win32event.WaitForSingleObject(process, TIMEOUT) != win32event.WAIT_OBJECT_0:
            raise RuntimeError("App did not close")
        check(proc.GetExitCodeProcess(process) == 0, "App exited unsuccessfully")
        return result
    finally:
        if win32event.WaitForSingleObject(process, 0) != win32event.WAIT_OBJECT_0:
            win32api.TerminateProcess(process, 1)
            win32event.WaitForSingleObject(process, TIMEOUT)
        process.Close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", nargs="+", type=Path)
    parser.add_argument("--runs", type=int, default=7)
    parser.add_argument("--outputs", type=Path, help="Keep the first measured plan and PNGs per EXE")
    args = parser.parse_args()
    if not 1 <= args.runs <= 100:
        parser.error("--runs must be between 1 and 100")
    data = sample()
    print(json.dumps({"input_sha256": hashlib.sha256(data).hexdigest()}))
    records = {exe: [] for exe in args.exe}
    differences = set()
    reference = None
    name = "OABench_" + secrets.token_hex(8)
    original = win32service.GetThreadDesktop(win32api.GetCurrentThreadId())
    desktop = win32service.CreateDesktop(name, 0, win.GENERIC_ALL, None)
    desktop.SetThreadDesktop()
    try:
        for run_id in range(args.runs + 1):
            for exe in (args.exe if run_id % 2 else reversed(args.exe)):
                with tempfile.TemporaryDirectory() as directory:
                    keep = None
                    if args.outputs and run_id == 1:
                        keep = args.outputs / str(args.exe.index(exe) + 1)
                        keep.mkdir(parents=True, exist_ok=False)
                    record = run(exe.resolve(strict=True), name, Path(directory), data, keep)
                    print(json.dumps(dict(record, run=run_id, exe=str(exe))), flush=True)
                    for key in ("saved", "plan", "orbit", "plan_size", "gl_size", "driver"):
                        if reference is not None and reference[key] != record[key]:
                            differences.add(key)
                    reference = reference or record
                    if run_id:  # Warm each EXE once before collecting samples.
                        records[exe].append(record)
    finally:
        original.SetThreadDesktop()
        desktop.CloseDesktop()
    for exe, trials in records.items():
        medians = {key: round(statistics.median(r[key] for r in trials), 3)
                   for key, value in trials[0].items() if isinstance(value, (int, float))}
        print(json.dumps(dict(median=medians, size=exe.stat().st_size, exe=str(exe))))
    check(not differences, f"Different outputs between runs: {sorted(differences)}")


if __name__ == "__main__":
    main()
