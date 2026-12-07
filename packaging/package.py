"""Builds the installers from the release binary; arguments go to the bundler.

The bundler (Tauri CLI) only reads its settings next to Cargo.toml, so they are copied there while it runs.
"""
import shutil
import subprocess
import sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
config = root / "tauri.conf.json"
npx = shutil.which("npx") or sys.exit("Node.js (npx) is required")

shutil.copyfile(root / "packaging" / "bundle.json", config)
try:
    status = subprocess.run([npx, "--yes", "@tauri-apps/cli@2.11.2", "bundle", *sys.argv[1:]], cwd=root).returncode
finally:
    config.unlink()
sys.exit(status)
