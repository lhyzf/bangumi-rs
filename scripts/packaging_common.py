"""Shared packaging checks and asset paths for Python 3.11+."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
ICONS = ROOT / "resources/icons"
LEGAL = ("LICENSE", "NOTICE", "THIRD-PARTY-NOTICES.txt")


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def version() -> str:
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    value = tomllib.loads(text)["workspace"]["package"]["version"]
    parts = value.split(".")
    require(len(parts) == 3 and all(p.isdecimal() and int(p) <= 65535 for p in parts),
            "expected a stable workspace version")
    return value


def digest(path: Path) -> str:
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def check_build(target: str, arch: str, smoke: bool) -> Path:
    source = Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")) / ("debug" if smoke else "release")
    exe = "bangumi.exe" if os.name == "nt" else "bangumi"
    result = subprocess.run([source / exe, "--bangumi-package-info"], check=True,
                            capture_output=True, timeout=15)
    info = json.loads(result.stdout)
    require(info["version"] == version() and info["arch"] == arch and info["target"] == target,
            "wrong version, architecture or distribution feature")
    require(info["scheme"] == "bangumi-rs", "incorrect OAuth scheme")
    require(info["debug"] == smoke, "smoke requires debug, distribution requires release")
    require(smoke or info["oauth"], "configure OAuth before building")
    return source


def export(package: Path, output: Path) -> None:
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("xb") as dest, package.open("rb") as src:
        shutil.copyfileobj(src, dest)
    require(digest(output) == digest(package), "copy failed")
    print(f"Packaged {output.name}  SHA256 {digest(output)}")
