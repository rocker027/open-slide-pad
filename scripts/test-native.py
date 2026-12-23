#!/usr/bin/env python3
"""每組原生測試各用空白目錄。只接受正常結束且輸出完整檢查結果的程序。"""
import argparse
import platform
import subprocess
import tempfile
from pathlib import Path


CHECKS = {
    "--workspace-smoke-test": (
        "WORKSPACE SMOKE ", "late_document", "stop_history_events", "stale_same_view", "zoom_native", "width_restore",
        "sleep_policy", "pause", "switch_menu", "switch_global", "preview_no_wake",
        "previous", "temporary", "keep_view", "undo_preferences", "focus_modes",
        "service_pasteboard", "preview_cancel", "import_batches", "site_icons", "icon_fallback",
        "pending_page", "page_focus", "lazy_layout", "first_stop_reload", "corrected_stop_reload", "keep_page",
        "generated_reload", "failed_page_focus", "dialog_keeps_focus",
    ),
    "--sleep-smoke-test": (
        "SLEEP SMOKE ", "background_sleep", "native_webview_released",
        "stale_callbacks_ignored", "restored_url", "restored_history",
        "restored_scroll", "hidden_active_released", "hidden_toggle_restored",
    ),
    "--smoke-test": (
        "SMOKE ", "target_blank_new_pad", "window_open_new_pad", "undo_close_pad",
        "chrome_ready", "remote_page_loaded", "native_menu_address", "focus_returned", "language_ipc",
        "select_policy", "load_failure_screen", "load_retry", "load_dismiss", "bookmark_import",
    ),
}


def run(binary, flag):
    with tempfile.TemporaryDirectory(prefix="open-slide-pad-smoke-") as data:
        child = subprocess.run(
            [binary, flag, "--data-dir", data],
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=90,
        )
    print(child.stdout, end="", flush=True)
    child.check_returncode()
    marker, *expected = CHECKS[flag]
    checks = {
        value for line in child.stdout.splitlines() if line.startswith(marker)
        for value in line[len(marker):].split()
    }
    missing = [key for key in expected if key + "=true" not in checks]
    if missing or any(not value.endswith("=true") for value in checks):
        raise SystemExit(f"{flag} failed or missing checks: {missing}")
    print(f"PASS {flag} ({len(checks)} checks)", flush=True)


if __name__ == "__main__":
    if platform.system() != "Darwin":
        raise SystemExit("Requires macOS")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, nargs="?", default=Path("target/debug/sliderust"))
    parser.add_argument("--offline", action="store_true", help="Skip the example.com integration")
    args = parser.parse_args()
    for mode in CHECKS:
        if not args.offline or mode != "--smoke-test":
            run(args.binary.resolve(), mode)
