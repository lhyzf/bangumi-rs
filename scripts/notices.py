#!/usr/bin/env python3
"""Generate THIRD-PARTY-NOTICES.txt from the resolved dependency graph.

Collect normal and build dependencies across the release targets and
index repeated license texts by content.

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
RELEASE_TARGETS = ("x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc", "aarch64-apple-darwin")
RELEASE_ROOTS = ("bangumi", "bangumi-cli")
LICENSE_NAMES = (
    "LICENSE",
    "LICENSE.txt",
    "LICENSE.md",
    "LICENSE-MIT",
    "LICENSE-APACHE",
    "COPYING",
    "COPYING.txt",
)


def cargo(command: str, *args: str) -> str:
    result = subprocess.run(
        ["cargo", command, "--locked", "--color", "never", *args],
        cwd=REPO_ROOT,
        capture_output=True,
        encoding="utf-8",
    )
    if result.returncode != 0:
        sys.exit(f"cargo {command} failed. Check the release targets, lockfile and registry access.")
    return result.stdout


def active_packages() -> set[str]:
    """Only the release binaries should activate optional dependencies."""
    tree = cargo(
        "tree", "--edges", "normal,build", "--prefix", "none", "--format", "{p}",
        *(arg for target in RELEASE_TARGETS for arg in ("--target", target)),
        *(arg for root in RELEASE_ROOTS for arg in ("-p", root)),
    )
    # Strip source paths and Cargo's repeated-subtree markers.
    return {line.split(" (")[0] for line in tree.splitlines() if line.strip()}


def target_packages(meta: dict, active: set[str]) -> dict[str, dict]:
    """Walk one target's resolved edges, retaining Cargo's package IDs."""
    packages = {pkg["id"]: pkg for pkg in meta["packages"]}
    nodes = {node["id"]: node for node in meta["resolve"]["nodes"]}
    members = set(meta["workspace_members"])
    pending = [key for key in members if packages[key]["name"] in RELEASE_ROOTS]
    seen = set()
    while pending:
        key = pending.pop()
        if key in seen:
            continue
        seen.add(key)
        # Metadata can enable features from dev-dependencies. Conversely, tree
        # selects build dependencies for the current host even with --target.
        # Keep required target edges and let the release tree gate optional ones.
        optional = {(d["name"], d["kind"]) for d in packages[key]["dependencies"] if d["optional"]}
        for dep in nodes[key]["deps"]:
            child = packages[dep["pkg"]]
            enabled = f"{child['name']} v{child['version']}" in active
            for edge in dep["dep_kinds"]:
                kind = edge["kind"]
                if kind in (None, "build") and (enabled or (child["name"], kind) not in optional):
                    pending.append(dep["pkg"])
                    break
    # Vendored dependencies are outside the workspace and need their own notices.
    return {key: packages[key] for key in seen - members}


def shipped_packages() -> list[dict]:
    active = active_packages()
    packages = {}
    for target in RELEASE_TARGETS:
        meta = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", target))
        packages.update(target_packages(meta, active))
    return sorted(packages.values(),
                  key=lambda p: (p["name"].lower(), p["version"], p["source"] or ""))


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


def render(packages: list[dict]) -> str:
    lines = [
        "THIRD-PARTY NOTICES",
        "===================",
        "",
        "Component | License | License and notice texts | Repository",
        "Matching texts are printed once. A dash means no license file was found in the package.",
        "",
    ]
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
    text = render(shipped_packages())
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
