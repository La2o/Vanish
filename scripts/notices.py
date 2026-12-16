"""Gather license files from locked Windows dependencies, including build tools."""
import json
from pathlib import Path
import subprocess
import sys

metadata = json.loads(subprocess.check_output([
    "cargo", "metadata", "--format-version", "1", "--locked", "--offline",
    "--filter-platform", "x86_64-pc-windows-msvc",
]))
packages = [p for p in metadata["packages"] if p["source"]]
roots = {p["name"]: Path(p["manifest_path"]).parent for p in packages}
extras = Path(__file__).parent / "licenses"
texts = {}
lines = [
    "Vanish | Windows build | Third-party notices",
    "The following components retain their own licenses. Build and test dependencies may also appear.",
    "Unmodified crate sources, including MPL-2.0 files, are available at the versioned links below.",
    "For offline use, cargo vendor --locked can gather copies before distribution.",
    "",
]
for p in packages:
    name, version = p["name"], p["version"]
    folder = Path(p["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if f.is_file() and f.name.upper().startswith(
        ("LICENSE", "LICENCE", "COPYRIGHT", "COPYING", "NOTICE")))
    if not files:
        if name.startswith("webview2-com"):
            files = [extras / "webview2-rs.txt"]
        elif name == "alloc-stdlib":
            files = [extras / "alloc-stdlib.txt"]
        elif name == "selectors":
            files = [roots["cssparser"] / "LICENSE"]
        else:
            raise ValueError(f"Review missing license for {name}")
    refs = []
    for file in files:
        content = file.read_text(encoding="utf-8-sig").strip()
        if not content:
            raise ValueError(f"Empty notice for {name}")
        refs.append(str(texts.setdefault(content, len(texts) + 1)))
    lines.extend([f"{name} {version} | {p['license']} | texts {', '.join(refs)}",
                  f"https://crates.io/api/v1/crates/{name}/{version}/download"])
for content, number in texts.items():
    lines.extend(["", f"========== Text {number} ==========", "", content])
Path(sys.argv[1]).write_text("\n".join(lines) + "\n", encoding="utf-8")
