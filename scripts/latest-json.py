"""Writes the updater manifest installed copies read: latest-json.py <assets dir> <version> <repo>"""
import json
import sys
from datetime import datetime, timezone
from pathlib import Path

assets, version, repo = Path(sys.argv[1]), sys.argv[2], sys.argv[3]
base = f"https://github.com/{repo}/releases/download/v{version}"

# File name to the platform keys it serves; plain "os-arch" keys are the fallback.
files = {}
for arch, key in (("x64", "x86_64"), ("arm64", "aarch64")):
    files[f"Radiocove_{version}_{arch}-setup.exe"] = [f"windows-{key}-nsis"]
    files[f"Radiocove_{version}_{arch}_en-US.msi"] = [f"windows-{key}", f"windows-{key}-msi"]
files["Radiocove_universal.app.tar.gz"] = [
    f"darwin-{key}{suffix}" for key in ("aarch64", "x86_64") for suffix in ("", "-app")
]
files[f"Radiocove_{version}_amd64.AppImage"] = ["linux-x86_64", "linux-x86_64-appimage"]
files[f"Radiocove_{version}_amd64.deb"] = ["linux-x86_64-deb"]
files[f"Radiocove_{version}_arm64.deb"] = ["linux-aarch64", "linux-aarch64-deb"]
files[f"Radiocove-{version}-1.x86_64.rpm"] = ["linux-x86_64-rpm"]
files[f"Radiocove-{version}-1.aarch64.rpm"] = ["linux-aarch64-rpm"]

platforms = {}
for name, keys in files.items():
    signature = assets / f"{name}.sig"
    if not (assets / name).is_file() or not signature.is_file():
        sys.exit(f"missing {name} or its signature")
    entry = {"signature": signature.read_text().strip(), "url": f"{base}/{name}"}
    platforms.update({key: entry for key in keys})

manifest = {
    "version": version,
    "notes": f"https://github.com/{repo}/releases/tag/v{version}",
    "pub_date": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "platforms": platforms,
}
(assets / "latest.json").write_text(json.dumps(manifest, indent=2) + "\n")
