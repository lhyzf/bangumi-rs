"""Release notices must cover native tools without admitting test-only crates."""

import json
import unittest
from unittest.mock import patch

import notices


def metadata(tool):
    # Include MCP through the desktop binary, but exclude unrelated workspace members.
    deps = {
        "bangumi": [("shared", None), ("bangumi-mcp", None), (tool, "build"), ("test-only", "dev")],
        "bangumi-mcp": [("shared", None), ("mcp-lib", None)],
        "unused": [("unused-lib", None)],
        "shared": [("vendored", None), ("optional", None)],
        tool: [("tool-lib", None)],
        "test-only": [("test-helper", None)],
    }
    names = set(deps) | {child for items in deps.values() for child, _ in items}
    packages, nodes = [], []
    for name in names:
        children = deps.get(name, [])
        packages.append({
            "id": name, "name": name, "version": "1.0.0", "source": None,
            "dependencies": [
                {"name": child, "kind": kind, "optional": child == "optional"}
                for child, kind in children
            ],
        })
        nodes.append({
            "id": name,
            "deps": [{"pkg": child, "dep_kinds": [{"kind": kind}]} for child, kind in children],
        })
    return {"packages": packages, "workspace_members": ["bangumi", "bangumi-mcp", "shared", "unused"],
            "resolve": {"nodes": nodes}}


class NoticesTest(unittest.TestCase):
    def test_native_build_dependencies_are_merged_on_every_host(self):
        def cargo(command, *args):
            self.assertEqual(command, "metadata")
            target = args[args.index("--filter-platform") + 1]
            tool = "apple-tool" if target.endswith("apple-darwin") else "windows-tool"
            return json.dumps(metadata(tool))

        for host in ("windows-tool", "apple-tool"):
            with (
                self.subTest(host=host),
                patch.object(notices, "cargo", cargo),
                patch.object(notices, "active_packages", return_value={f"{host} v1.0.0"}),
            ):
                result = notices.shipped_packages()
                self.assertEqual([p["name"] for p in result], [
                    "apple-tool", "mcp-lib", "tool-lib", "vendored", "windows-tool",
                ])

    def test_optional_dependencies_require_the_release_version(self):
        meta = metadata("native-tool")
        self.assertNotIn("optional", notices.target_packages(meta, {"optional v2.0.0"}))
        self.assertIn("optional", notices.target_packages(meta, {"optional v1.0.0"}))


if __name__ == "__main__":
    unittest.main()
