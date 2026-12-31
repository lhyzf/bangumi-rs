#!/usr/bin/env python3
"""Package unsigned Windows builds for GitHub (ZIP) or Microsoft Store (MSIX)."""

import argparse
import hashlib
import json
import os
import platform
from pathlib import Path
import shutil
from string import Template
import struct
import subprocess
import tempfile
from xml.sax.saxutils import escape
from xml.etree import ElementTree
import zipfile

from packaging_common import ICONS, LEGAL, ROOT, check_build, digest, export, require, version

TEMPLATES = ROOT / "packaging/windows"
RUST_ARCH = {"x64": "x86_64", "arm64": "aarch64"}
PE_MACHINE = {"x64": 0x8664, "arm64": 0xAA64}
LOGOS = {"StoreLogo.png": 50, "Square44x44Logo.png": 44, "Square150x150Logo.png": 150}
PROFILE = "ltd.z19.bangumi-rs"


def check_window_icon(exe: Path) -> None:
    """GPUI loads the executable's RT_GROUP_ICON resource 1 on Windows."""
    import ctypes

    kernel = ctypes.WinDLL("kernel32")
    kernel.LoadLibraryExW.restype = ctypes.c_void_p
    kernel.FindResourceW.restype = ctypes.c_void_p
    # LOAD_LIBRARY_AS_DATAFILE maps only the resources, including for ARM64.
    module = ctypes.c_void_p(kernel.LoadLibraryExW(str(exe.resolve()), None, 2))
    require(bool(module), "could not open Windows application resources")
    try:
        require(bool(kernel.FindResourceW(module, 1, 14)), "missing Windows application icon")
    finally:
        kernel.FreeLibrary(module)


def check_pe(exe: Path, arch: str, *, gui: bool) -> None:
    with exe.open("rb") as image:
        image.seek(0x3c)
        pe, = struct.unpack("<I", image.read(4))
        image.seek(pe)
        require(image.read(4) == b"PE\0\0", "invalid PE header")
        require(image.read(2) == struct.pack("<H", PE_MACHINE[arch]), f"incorrect architecture: {exe.name}")
        image.seek(pe + 24 + 68)
        require(image.read(2) == struct.pack("<H", 2 if gui else 3), f"wrong subsystem: {exe.name}")
    if gui:
        check_window_icon(exe)


def check_gui(source: Path, work: Path) -> None:
    """Verify that a windowed executable still works as an MCP subprocess."""
    exe = source / "bangumi.exe"
    profile = work / f"{PROFILE}-demo"
    profile.mkdir()
    (profile / "settings.json").write_text('{"mcpEnabled":true,"mcpLog":true}', encoding="utf-8")
    query = (b'{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18",'
             b'"clientInfo":{"name":"Smoke Client","version":"private"}}}\n'
             b'{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_cache_size"}}\n')
    result = subprocess.run([exe, "--demo", "--mcp"], check=True, capture_output=True,
                            input=query, timeout=15, env=dict(os.environ, APPDATA=str(work),
                                                             LOCALAPPDATA=str(work)))
    replies = [json.loads(line) for line in result.stdout.splitlines()]
    require(len(replies) == 2 and replies[1]["result"]["isError"] is False, "MCP stdio failed")
    log = (profile / "logs/mcp.jsonl").read_bytes()
    records = [json.loads(line) for line in log.splitlines()]
    require(log.endswith(b"\n") and len(records) == 2, "MCP JSONL framing failed")
    expected = [("initialize", None), ("tools/call", "get_cache_size")]
    for record, (operation, tool) in zip(records, expected, strict=True):
        require(isinstance(record, dict) and type(record.get("time_ms")) is int and record["time_ms"] > 0
                and type(record.get("duration_ms")) is int and record["duration_ms"] >= 0
                and record == {"time_ms": record["time_ms"], "duration_ms": record["duration_ms"],
                               "client": "Smoke Client", "operation": operation, "tool": tool,
                               "decision": "allowed", "result": "ok", "error": None},
                "MCP audit record failed")


def payload(work: Path, source: Path, *, cli: bool) -> Path:
    folder = work / "payload"
    folder.mkdir()
    for name in LEGAL:
        shutil.copyfile(ROOT / name, folder / name)
    shutil.copyfile(source / "bangumi.exe", folder / "bangumi.exe")
    if cli:
        shutil.copyfile(source / "bangumi-cli.exe", folder / "bangumi-cli.exe")
    return folder


def portable(work: Path, source: Path, arch: str) -> Path:
    folder = payload(work, source, cli=True)
    suffix = "x86_64" if arch == "x64" else "arm64"
    output = work / f"Bangumi_{version()}_windows-{suffix}.zip"
    with zipfile.ZipFile(output, "x", zipfile.ZIP_DEFLATED) as package:
        for path in sorted(folder.rglob("*")):
            if path.is_file():
                package.write(path, path.relative_to(folder).as_posix())
    with zipfile.ZipFile(output) as package:
        require(package.testzip() is None, "corrupt ZIP")
        require(set(package.namelist()) == {*LEGAL, "bangumi.exe", "bangumi-cli.exe"}, "incorrect ZIP layout")
    return output


def makeappx(arch: str) -> Path:
    root = Path(os.environ["ProgramFiles(x86)"]) / "Windows Kits/10/bin"
    for cpu in dict.fromkeys((arch, "x64")):
        paths = [p for p in root.glob(f"*/{cpu}/makeappx.exe")
                 if all(s.isdecimal() for s in p.parent.parent.name.split("."))]
        if paths:
            return max(paths, key=lambda p: tuple(map(int, p.parent.parent.name.split("."))))
    command = shutil.which("makeappx.exe")
    if not command:
        raise ValueError("Install Windows SDK with MakeAppx")
    return Path(command)


def check_shared_profile(manifest: str) -> None:
    """Check the expanded KnownFolder tokens before handing the manifest to MakeAppx."""
    root = ElementTree.fromstring(manifest)
    ns = {
        "desktop6": "http://schemas.microsoft.com/appx/manifest/desktop/windows10/6",
        "v": "http://schemas.microsoft.com/appx/manifest/virtualization/windows10",
        "rescap": "http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities",
    }
    require(root.find(".//rescap:Capability[@Name='unvirtualizedResources']", ns) is not None,
            "missing shared AppData capability")
    require(root.findtext(".//desktop6:FileSystemWriteVirtualization", namespaces=ns) == "disabled",
            "missing Windows 10 AppData fallback")
    paths = [node.text for node in root.findall(".//v:ExcludedDirectory", ns)]
    expected = {f"$(KnownFolder:{folder})\\{PROFILE}" for folder in ("LocalAppData", "RoamingAppData")}
    require(len(paths) == len(expected) and set(paths) == expected, "unexpected AppData exclusions")


def msix(work: Path, source: Path, args: argparse.Namespace) -> Path:
    folder = payload(work, source, cli=False)
    metadata = dict(identity=args.identity, publisher=args.publisher,
                    display=args.display, publisher_display=args.publisher_display)
    if args.smoke:
        metadata = dict(identity="Contoso.BangumiTest", publisher="CN=Contoso",
                        display="Bangumi Test", publisher_display="Contoso")
    else:
        require(all(value.strip() for value in metadata.values()),
                "provide Partner Center identity, publisher and both display names")
    values = {key: escape(value, {'"': "&quot;"}) for key, value in metadata.items()}
    xml = Template((TEMPLATES / "AppxManifest.xml").read_text(encoding="utf-8"))
    release_version = version()
    manifest = xml.substitute(values, version=release_version, arch=args.arch)
    check_shared_profile(manifest)
    (folder / "AppxManifest.xml").write_text(manifest, encoding="utf-8")
    (folder / "Assets").mkdir()
    for name, size in LOGOS.items():
        asset = args.assets / name if args.assets else ICONS / f"{Path(name).stem}.scale-100.png"
        png = asset.read_bytes()
        require(png.startswith(b"\x89PNG\r\n\x1a\n") and png[16:24] == struct.pack(">II", size, size),
                f"expected {name} at {size}x{size}")
        (folder / "Assets" / name).write_bytes(png)
    output = work / f"Bangumi_{release_version}_{args.arch}.msix"
    subprocess.run([makeappx(native_arch()), "pack", "/d", folder, "/p", output, "/o"], check=True)
    # Reopen all payloads to catch incorrect paths and missing notices.
    with zipfile.ZipFile(output) as package:
        require(package.testzip() is None, "corrupt MSIX")
        for path in folder.rglob("*"):
            if path.is_file():
                name = path.relative_to(folder).as_posix()
                with package.open(name) as entry:
                    require(hashlib.file_digest(entry, "sha256").hexdigest() == digest(path),
                            f"MSIX payload mismatch: {name}")
    return output


def native_arch() -> str:
    return "arm64" if platform.machine().lower() in ("arm64", "aarch64") else "x64"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("channel", choices=("store", "zip"))
    parser.add_argument("--arch", choices=tuple(RUST_ARCH), default=native_arch())
    parser.add_argument("--smoke", action="store_true", help="use debug builds and discard test package")
    parser.add_argument("--identity", default=os.getenv("STORE_IDENTITY", ""))
    parser.add_argument("--publisher", default=os.getenv("STORE_PUBLISHER", ""))
    parser.add_argument("--display", default=os.getenv("STORE_DISPLAY", ""))
    parser.add_argument("--publisher-display", default=os.getenv("STORE_PUBLISHER_DISPLAY", ""))
    parser.add_argument("--assets", type=Path)
    args = parser.parse_args()
    require(os.name == "nt", "use a Windows developer shell")
    store = args.channel == "store"
    source = check_build("microsoft-store" if store else "direct", RUST_ARCH[args.arch], args.smoke)
    check_pe(source / "bangumi.exe", args.arch, gui=True)
    if not store:
        check_pe(source / "bangumi-cli.exe", args.arch, gui=False)
    with tempfile.TemporaryDirectory(prefix="bangumi-windows-") as temp:
        work = Path(temp)
        if args.smoke:
            check_gui(source, work)
        if store:
            package = msix(work, source, args)
        else:
            package = portable(work, source, args.arch)
        if args.smoke:
            print(f"{args.channel} {args.arch} packaging smoke passed. No installation or upload.")
            return
        export(package, ROOT / "dist" / ("store" if store else "assets") / package.name)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, KeyError, subprocess.SubprocessError, zipfile.BadZipFile) as error:
        raise SystemExit(str(error) if isinstance(error, ValueError) else "Windows packaging failed") from None
