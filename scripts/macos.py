#!/usr/bin/env python3
"""Build a Finder-launchable Apple Silicon application and disk image."""

import argparse
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile

from packaging_common import ICONS, LEGAL, ROOT, check_build, export, require, version


def bundle(stage: Path, source: Path) -> Path:
    app = stage / "Bangumi.app"
    contents = app / "Contents"
    executables = contents / "MacOS"
    resources = contents / "Resources"
    executables.mkdir(parents=True)
    resources.mkdir()
    shutil.copyfile(source / "bangumi", executables / "bangumi")
    (executables / "bangumi").chmod(0o755)
    for name in LEGAL:
        shutil.copyfile(ROOT / name, resources / name)
    identifier = "rs.bangumi.desktop"
    metadata = dict(CFBundleIdentifier=identifier, CFBundleName="Bangumi",
                    CFBundleExecutable="bangumi", CFBundlePackageType="APPL",
                    CFBundleIconFile="Bangumi.icns", CFBundleInfoDictionaryVersion="6.0",
                    CFBundleVersion=version(), CFBundleShortVersionString=version(),
                    NSHighResolutionCapable=True,
                    CFBundleURLTypes=[dict(CFBundleURLName=identifier,
                                           CFBundleTypeRole="Viewer",
                                           CFBundleURLSchemes=["bangumi-rs"])])
    (contents / "Info.plist").write_bytes(plistlib.dumps(metadata))
    return app


def icon(work: Path, app: Path) -> None:
    icons = work / "Bangumi.iconset"
    icons.mkdir()
    # Reuse transparent icons at their native sizes.
    sizes = {n: ICONS / f"Square44x44Logo.altform-unplated_targetsize-{n}.png"
             for n in (16, 32, 256)}
    for size in (16, 32, 128, 256, 512):
        for scale, suffix in ((1, ""), (2, "@2x")):
            pixels = size * scale
            target = icons / f"icon_{size}x{size}{suffix}.png"
            if pixels in sizes:
                shutil.copyfile(sizes[pixels], target)
            else:
                subprocess.run(["sips", "--resampleHeightWidth", str(pixels), str(pixels),
                                sizes[256], "--out", target], check=True, capture_output=True)
                sizes[pixels] = target
    output = app / "Contents/Resources/Bangumi.icns"
    subprocess.run(["iconutil", "--convert", "icns", icons, "--output", output], check=True)
    with output.open("rb") as image:
        require(image.read(4) == b"icns" and int.from_bytes(image.read(4), "big") == output.stat().st_size,
                "invalid macOS application icon")


def check_entry_points(app: Path, home: Path) -> None:
    """Exercise the signed app without Finder, a real profile or Keychain access."""
    exe = app / "Contents/MacOS/bangumi"
    require(list(exe.parent.iterdir()) == [exe], "expected a single application executable")
    profile = home / "Library/Application Support/ltd.z19.bangumi-rs-demo"
    profile.mkdir(parents=True)
    (profile / "settings.json").write_text('{"mcpEnabled":true}', encoding="utf-8")
    env = dict(os.environ, HOME=str(home))
    cli = subprocess.run([exe, "--cli", "--demo", "cache-size"], env=env,
                         capture_output=True, check=True, timeout=15)
    require(json.loads(cli.stdout) == {"cache_bytes": 0}, "unexpected CLI response")
    invalid = subprocess.run([exe, "--cli", "--demo", "unknown"], env=env,
                             capture_output=True, timeout=15)
    require(invalid.returncode == 2 and not invalid.stdout
            and "bangumi --cli" in json.loads(invalid.stderr)["error"], "incorrect CLI usage")
    query = b'{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_cache_size"}}\n'
    mcp = subprocess.run([exe, "--demo", "--mcp"], env=env, input=query,
                         capture_output=True, check=True, timeout=15)
    require(json.loads(mcp.stdout)["result"]["isError"] is False, "MCP stdio failed")
    require(not (profile / "gui.lock").exists(), "console mode started the GUI")


def dmg(work: Path, source: Path) -> Path:
    stage = work / "volume"
    app = bundle(stage, source)
    icon(work, app)
    subprocess.run(["plutil", "-lint", app / "Contents/Info.plist"], check=True)
    subprocess.run(["lipo", app / "Contents/MacOS/bangumi", "-verify_arch", "arm64"], check=True)
    # One identity for the GUI, CLI and MCP. This still provides no Developer ID.
    subprocess.run(["codesign", "--force", "--sign", "-", "--timestamp=none", app], check=True)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
    check_entry_points(app, work / "home")
    (stage / "Applications").symlink_to("/Applications", target_is_directory=True)
    output = work / f"Bangumi_{version()}_macos-aarch64.dmg"
    subprocess.run(["hdiutil", "create", "-volname", "Bangumi", "-srcfolder", stage,
                    "-format", "UDZO", "-o", output], check=True)
    subprocess.run(["hdiutil", "verify", output], check=True)
    return output


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--smoke", action="store_true", help="check and discard a debug DMG")
    args = parser.parse_args()
    require(sys.platform == "darwin", "run on macOS")
    source = check_build("direct", "aarch64", args.smoke)
    with tempfile.TemporaryDirectory(prefix="bangumi-mac-") as temp:
        package = dmg(Path(temp), source)
        if not args.smoke:
            export(package, ROOT / "dist/assets" / package.name)


if __name__ == "__main__":
    main()
