#!/usr/bin/env python3
"""Fast repository checks, independent of the host operating system."""

import json
from pathlib import Path
import re
import subprocess
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parents[1]
CORE = "bangumi-core"
VIEW = "bangumi-view-logic"
APP = "bangumi-app"
MCP = "bangumi-mcp"
EDGES = {
    CORE: set(), VIEW: {CORE}, APP: {CORE, VIEW},
    MCP: {CORE, VIEW, APP}, "bangumi": {CORE, VIEW, APP, MCP},
}


def layers():
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT))
    packages = {p["name"]: p for p in metadata["packages"]}
    if packages.keys() != EDGES.keys():
        yield "Update the workspace dependency policy in scripts/check_repo.py"
    binaries = [(name, target["name"]) for name, package in packages.items()
                for target in package["targets"] if "bin" in target["kind"]]
    if binaries != [("bangumi", "bangumi")]:
        yield "The desktop application must be the only workspace executable"
    for name, package in packages.items():
        for dep in package["dependencies"]:
            target = dep["name"]
            if dep.get("path") and target not in EDGES.get(name, set()):
                yield f"Unexpected local dependency: {name} -> {target}"
            if name != "bangumi" and target.startswith("gpui"):
                yield f"UI dependency in {name}: {target}"
            if name in {CORE, VIEW} and target in {"ureq", "reqwest", "windows", "objc2"}:
                yield f"Platform/transport dependency in {name}: {target}"


def messages(node, key=""):
    if isinstance(node, dict) and set(node) != {"one", "other"}:
        for field, child in node.items():
            yield from messages(child, f"{key}.{field}")
    else:
        variants = node.values() if isinstance(node, dict) else [node]
        yield key, {word for text in variants for word in re.findall(r"\{(\w+)\}", text)}


def catalogs():
    def read(locale):
        result = {}
        for path in (ROOT / "locales" / locale).glob("*.json"):
            data = json.loads(path.read_text(encoding="utf-8"))
            result.update(messages(data, path.stem))
        return result

    zh, en = read("zh-CN"), read("en-US")
    for key in sorted(zh.keys() | en.keys()):
        if zh.get(key) != en.get(key):
            yield f"Locale key or placeholders differ: {key}"


def tracked_files():
    # Source archives have no index. Ignore personal and machine-wide Git rules.
    if not (ROOT / ".git").exists():
        return
    ignored = subprocess.check_output(
        ["git", "ls-files", "-ci", "-z", "--exclude-per-directory=.gitignore"], cwd=ROOT)
    if ignored:
        yield ("Tracked files match repository ignore rules. Review locally with "
               "git ls-files -ci --exclude-per-directory=.gitignore")


def credentials():
    # Generic secret scanners can miss Bangumi application credentials.
    # Report paths only, never the line that triggered a finding.
    literal = re.compile(
        r'\b(?:const|static)\s+(?:BANGUMI_)?CLIENT_(?:ID|SECRET)\s*:\s*'
        r"&\s*(?:'static\s+)?str\s*=\s*" r'(?:r#*)?"[^"]+"')
    for folder in ["crates", "src-gpui", "tools"]:
        for path in (ROOT / folder).rglob("*.rs"):
            if literal.search(path.read_text(encoding="utf-8")):
                yield f"Hard-coded OAuth configuration in {path.relative_to(ROOT)}"


def links():
    # Project docs use plain ATX headings. Keep fragments in sync across moves.
    docs = list(ROOT.glob("*.md"))
    for folder in ["docs", "changelog", ".github", "crates", "src-gpui"]:
        docs.extend((ROOT / folder).rglob("*.md"))
    for path in docs:
        text = path.read_text(encoding="utf-8")
        for target in re.findall(r"\]\(([^)\s]+)\)", text):
            if re.match(r"^[a-zA-Z][\w+.-]*:|^//", target):
                continue
            name, _, fragment = target.partition("#")
            dest = (path.parent / unquote(name)).resolve() if name else path
            if not dest.is_relative_to(ROOT) or not dest.exists():
                yield f"Broken local link in {path.relative_to(ROOT)}"
            elif fragment and dest.suffix == ".md" and dest.is_file():
                headings = re.findall(r"^#{1,6} +(.+)$", dest.read_text(encoding="utf-8"), re.M)
                anchors = {re.sub(r"[^\w -]", "", h.lower()).replace(" ", "-") for h in headings}
                if unquote(fragment) not in anchors:
                    yield f"Broken heading link in {path.relative_to(ROOT)}: {dest.name}"


if __name__ == "__main__":
    errors = [*layers(), *catalogs(), *tracked_files(), *credentials(), *links()]
    if errors:
        raise SystemExit("\n".join(errors))
    print("Repository checks passed.")
