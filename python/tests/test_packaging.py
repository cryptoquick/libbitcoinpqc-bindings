"""LOW: setup.py packages only bitcoinpqc; MANIFEST/README packaging nits."""

import os
import subprocess
import sys
import textwrap
import re
import unittest
from pathlib import Path

try:
    from setuptools import find_packages
except ImportError:
    find_packages = None

_PYTHON_ROOT = Path(__file__).resolve().parent.parent
_THIS_FILE = Path(__file__).resolve()


class TestPackaging(unittest.TestCase):
    def test_import_does_not_abort_when_setuptools_missing(self):
        """Discover must load this module if setuptools is absent (Neon miss)."""
        script = textwrap.dedent(
            f"""
            import builtins
            import importlib.util
            import sys

            real = builtins.__import__

            def blocked(name, *args, **kwargs):
                if name == "setuptools" or name.startswith("setuptools."):
                    raise ImportError("No module named 'setuptools'")
                return real(name, *args, **kwargs)

            builtins.__import__ = blocked
            sys.modules.pop("setuptools", None)
            spec = importlib.util.spec_from_file_location(
                "test_packaging_noss",
                {str(_THIS_FILE)!r},
            )
            mod = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(mod)
            assert mod.find_packages is None, mod.find_packages
            print("import_ok")
            """
        )
        result = subprocess.run(
            [sys.executable, "-c", script],
            cwd=str(_PYTHON_ROOT),
            env={**os.environ, "PYTHONDONTWRITEBYTECODE": "1"},
            capture_output=True,
            text=True,
        )
        self.assertEqual(
            result.returncode,
            0,
            f"test_packaging must import without setuptools:\n"
            f"{result.stdout}\n{result.stderr}",
        )
        self.assertIn("import_ok", result.stdout)

    def test_find_packages_only_packages_bitcoinpqc(self):
        setup_text = (_PYTHON_ROOT / "setup.py").read_text(encoding="utf-8")
        self.assertIsNone(
            re.search(r"packages\s*=\s*find_packages\(\s*\)", setup_text),
            "find_packages() must not package p2mr/tests/examples",
        )
        uses_include = re.search(
            r"find_packages\(\s*include\s*=", setup_text
        ) is not None
        uses_explicit = re.search(
            r"packages\s*=\s*\[\s*['\"]bitcoinpqc['\"]", setup_text
        ) is not None
        self.assertTrue(
            uses_include or uses_explicit,
            "setup.py must package only bitcoinpqc",
        )
        if find_packages is None:
            self.skipTest("setuptools is required for find_packages runtime check")
        unfiltered = set(find_packages(where=str(_PYTHON_ROOT)))
        self.assertTrue(
            {"p2mr", "tests", "examples"} & unfiltered,
            f"unfiltered find_packages should see extra packages; got {unfiltered}",
        )
        filtered = set(
            find_packages(
                where=str(_PYTHON_ROOT),
                include=["bitcoinpqc", "bitcoinpqc.*"],
            )
        )
        self.assertEqual(filtered, {"bitcoinpqc"})

    def test_manifest_in_does_not_include_missing_python_license(self):
        text = (_PYTHON_ROOT / "MANIFEST.in").read_text(encoding="utf-8")
        python_license = _PYTHON_ROOT / "LICENSE"
        for raw in text.splitlines():
            line = raw.strip()
            if not line or line.startswith("#") or "LICENSE" not in line:
                continue
            if line == "include LICENSE" and not python_license.is_file():
                self.fail(
                    "MANIFEST.in includes python/LICENSE, which does not exist"
                )
            if line.startswith("include "):
                rel = line.split(None, 1)[1]
                path = (_PYTHON_ROOT / rel).resolve()
                self.assertTrue(
                    path.is_file(),
                    f"MANIFEST.in {line!r} does not exist at {path}",
                )

    def test_setup_py_readme_fallback_is_reachable(self):
        text = (_PYTHON_ROOT / "setup.py").read_text(encoding="utf-8")
        exists_pos = text.find("os.path.exists")
        open_pos = text.find("open(")
        self.assertGreaterEqual(exists_pos, 0, "README fallback needs os.path.exists")
        self.assertGreaterEqual(open_pos, 0)
        self.assertLess(
            exists_pos,
            open_pos,
            "README fallback must check existence before opening README.md",
        )
        self.assertIn("README.md", text)


if __name__ == "__main__":
    unittest.main()
