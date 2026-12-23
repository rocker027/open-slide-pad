#!/usr/bin/env python3
"""macOS 主程序待機量測。cross 與 cycles 使用 16 秒，其餘模式 60 秒。"""
import argparse
import ctypes
import json
import platform
import subprocess
import tempfile
import time
from pathlib import Path


def counters(pid):
    # Darwin SDK sys/resource.h, rusage_info_v0，時間為 mach absolute time。
    system = ctypes.CDLL("/usr/lib/libSystem.B.dylib", use_errno=True)
    usage = (ctypes.c_uint64 * 12)()
    if system.proc_pid_rusage(pid, 0, ctypes.byref(usage)):
        raise OSError(ctypes.get_errno(), "proc_pid_rusage")
    timebase = (ctypes.c_uint32 * 2)()
    if system.mach_timebase_info(ctypes.byref(timebase)):
        raise OSError("mach_timebase_info")
    cpu_ms = (usage[2] + usage[3]) * timebase[0] / timebase[1] / 1_000_000
    return {"cpu_ms": cpu_ms, "idlew": usage[4], "interrupt_wakeups": usage[5]}


def measure(binary, mode):
    seconds = 16 if mode in ("cross", "cycles") else 60
    with tempfile.TemporaryDirectory(prefix="open-slide-pad-standby-") as directory:
        with subprocess.Popen(
            [binary, "--standby-smoke-test", mode, "--data-dir", directory],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
        ) as child:
            try:
                time.sleep(4)
                if child.poll() is not None:
                    raise RuntimeError(child.stderr.read() or "Measurement failed to start")
                start = time.monotonic()
                before = counters(child.pid)
                time.sleep(seconds)
                after = counters(child.pid)
                elapsed = time.monotonic() - start
                out, err = child.communicate(timeout=15)
                if child.returncode or f"STANDBY seconds={seconds}" not in out:
                    raise RuntimeError(err + out)
                result = {name: round(after[name] - value, 3) for name, value in before.items()}
                result.update(mode=mode, seconds=round(elapsed, 3),
                              polls=int(out.split("polls=")[-1].split()[0]),
                              displays=int(err.split("displays=")[-1].split()[0]))
                if mode in ("cross", "cycles"):
                    result.update(json.loads(out.split("EDGE ")[-1]))
                print(json.dumps(result), flush=True)
            finally:
                if child.poll() is None:
                    child.terminate()


if __name__ == "__main__":
    if platform.system() != "Darwin":
        raise SystemExit("Requires macOS")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, nargs="?", default=Path("target/debug/sliderust"))
    parser.add_argument("modes", nargs="*", help="idle, motion, off, pinned, cross, cycles")
    args = parser.parse_args()
    for scenario in args.modes or ["idle", "motion", "off"]:
        if scenario not in {"idle", "motion", "off", "pinned", "cross", "cycles"}:
            parser.error(f"Unknown mode: {scenario}")
        measure(args.binary.resolve(), scenario)
