#!/usr/bin/env python3
"""Generate THIRD-PARTY-NOTICES.txt from the resolved dependency graph.

Reads `cargo metadata` (locked), resolves every registry package to its
extracted source directory and indexes repeated texts by content.

Usage:
    python3 scripts/notices.py            # write THIRD-PARTY-NOTICES.txt
    python3 scripts/notices.py --check    # verify the file is up to date
"""

from __future__ import annotations

import hashlib
import json
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
OUTPUT = REPO_ROOT / "THIRD-PARTY-NOTICES.txt"
LICENSE_NAMES = (
    "LICENSE",
    "LICENSE.txt",
    "LICENSE.md",
    "LICENSE-MIT",
    "LICENSE-APACHE",
    "COPYING",
    "COPYING.txt",
)


def cargo_metadata() -> dict:
    result = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=REPO_ROOT,
        capture_output=True,
        encoding="utf-8",
    )
    if result.returncode != 0:
        sys.exit("cargo metadata failed. Check the lockfile and registry access.")
    return json.loads(result.stdout)


def shipped_ids(meta: dict) -> set[str]:
    """Package ids reachable (normal + build edges) from the shipped binaries.

    All release targets must produce the same inventory, regardless of
    which one regenerates this file.
    """
    result = subprocess.run(
        [
            "cargo",
            "tree",
            "--locked",
            "--target",
            "x86_64-pc-windows-msvc",
            "--target",
            "aarch64-pc-windows-msvc",
            "--target",
            "aarch64-apple-darwin",
            "--edges",
            "normal,build",
            "--prefix",
            "none",
            "--format",
            "{p}",
            "-p",
            "bangumi",
            "-p",
            "bangumi-cli",
        ],
        cwd=REPO_ROOT,
        capture_output=True,
        encoding="utf-8",
    )
    if result.returncode != 0:
        sys.exit("cargo tree failed. Check the release targets and lockfile.")
    ids = set()
    for line in result.stdout.splitlines():
        line = line.strip()
        if line:
            # "{p}" prints `name vversion (source)`, or `name vversion` for
            # path packages; compare on the source-less identity.
            ids.add(line.split(" (")[0])
    return ids


def license_files(manifest_path: Path) -> list[Path]:
    root = manifest_path.parent
    entries = sorted(root.iterdir(), key=lambda p: p.name)
    found = [p for name in LICENSE_NAMES for p in entries
             if p.name.casefold() == name.casefold() and p.is_file()]
    # Bundled assets (for example Lucide) can have separate grants.
    found.extend(p for p in entries if p.is_file() and p not in found
                 and p.name.casefold().startswith(("license-", "license.", "notice", "copying.")))
    # Some crates keep license texts in a LICENSES/ subdirectory.
    for folder in entries:
        if folder.name.casefold() == "licenses" and folder.is_dir():
            found.extend(sorted((p for p in folder.iterdir() if p.is_file()), key=lambda p: p.name))
    return found


def render(meta: dict) -> str:
    lines = [
        "THIRD-PARTY NOTICES",
        "===================",
        "",
        "Component | License | License and notice texts | Repository",
        "Matching texts are printed once. A dash means no license file was found in the package.",
        "",
    ]
    shipped = shipped_ids(meta)
    packages = [
        p
        for p in meta["packages"]
        # Registry crates plus vendored third-party trees; workspace members
        # are covered by the repository's own LICENSE.
        if (p["source"] is not None or "vendor" in Path(p["manifest_path"]).parts)
        and f"{p['name']} v{p['version']}" in shipped
    ]
    packages.sort(key=lambda p: (p["name"].lower(), p["version"], p["source"] or ""))
    texts = {}
    for pkg in packages:
        refs = []
        for path in license_files(Path(pkg["manifest_path"])):
            raw = path.read_text(encoding="utf-8", errors="replace").strip()
            body = "\n".join(line.rstrip() for line in raw.split("\n"))
            if not body:
                continue
            key = hashlib.sha256(body.encode()).hexdigest()[:12]
            if texts.setdefault(key, body) != body:
                sys.exit("License text ID collision")
            if key not in refs:
                refs.append(key)
        lines.append(f"{pkg['name']} {pkg['version']} | {pkg.get('license') or 'see source'} | "
                     f"{', '.join(refs) or '-'} | {pkg.get('repository') or 'https://crates.io/crates/' + pkg['name']}")
    if not any("Apache License" in body and "END OF TERMS AND CONDITIONS" in body
               and "TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION" in body
               for body in texts.values()):
        sys.exit("Missing full Apache-2.0 text")
    for key, body in sorted(texts.items()):
        lines.extend(("", f"[{key}]", body))
    return "\n".join(lines).rstrip() + "\n"


def main() -> None:
    text = render(cargo_metadata())
    if "--check" in sys.argv[1:]:
        current = OUTPUT.read_text(encoding="utf-8") if OUTPUT.exists() else ""
        if current != text:
            sys.exit(
                "THIRD-PARTY-NOTICES.txt is stale; "
                "run `python3 scripts/notices.py` to regenerate."
            )
        print("THIRD-PARTY-NOTICES.txt is up to date.")
        return
    OUTPUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {OUTPUT.relative_to(REPO_ROOT)} ({len(text.encode('utf-8'))} bytes)")


if __name__ == "__main__":
    main()
