"""MED-1: loader search roots, find_library, and soname fallback."""

import os
import sys
import unittest
from pathlib import Path

_PYTHON_ROOT = Path(__file__).resolve().parent.parent
_SRC = _PYTHON_ROOT / "bitcoinpqc" / "bitcoinpqc.py"

sys.path.insert(0, str(_PYTHON_ROOT))

import bitcoinpqc  # noqa: E402


class TestLibrarySearch(unittest.TestCase):
    def test_library_search_roots_do_not_use_path_cwd(self):
        text = _SRC.read_text(encoding="utf-8")
        self.assertNotIn("Path.cwd()", text)

    def test_library_search_roots_include_lib64_multiarch_and_homebrew(self):
        roots = [
            os.path.normpath(str(path))
            for path in bitcoinpqc.bitcoinpqc._library_search_roots()
        ]
        expected = (
            "/usr/lib64",
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib/aarch64-linux-gnu",
            "/opt/homebrew/lib",
        )
        for path in expected:
            self.assertIn(
                os.path.normpath(path),
                roots,
                f"missing search root {path}; roots={roots}",
            )

    def test_system_fallback_names_include_so_and_dylib_sonames(self):
        names = bitcoinpqc.bitcoinpqc._system_fallback_names()
        self.assertIn("libbitcoinpqc.so", names)
        self.assertIn("libbitcoinpqc.dylib", names)

    def test_system_fallback_names_source_uses_find_library(self):
        text = _SRC.read_text(encoding="utf-8")
        start = text.find("def _system_fallback_names")
        end = text.find("\ndef _load_native_library")
        self.assertGreaterEqual(start, 0)
        self.assertGreater(end, start)
        body = text[start:end]
        self.assertIn("find_library", body)
        self.assertIn(".so", body)
        self.assertIn(".dylib", body)

    def test_load_native_library_checks_required_symbols_in_fallback_loop(self):
        text = _SRC.read_text(encoding="utf-8")
        start = text.find("def _load_native_library")
        end = text.find("\n_lib, _lib_path")
        self.assertGreaterEqual(start, 0)
        self.assertGreater(end, start)
        body = text[start:end]
        fallback = body.find("for name in _system_fallback_names")
        self.assertGreaterEqual(fallback, 0)
        self.assertIn("_missing_required_functions", body[fallback:])


if __name__ == "__main__":
    unittest.main()
