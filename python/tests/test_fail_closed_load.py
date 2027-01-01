"""Fail-closed native library load: missing or invalid libbitcoinpqc must raise."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

_PYTHON_ROOT = Path(__file__).resolve().parent.parent

# Split so this test file is not a false positive in a package scan.
_FORBIDDEN = (
    "Mock" + "Lib",
    "_MOCK" + "_MODE",
    "BITCOINPQC_ALLOW" + "_MOCK",
    "Mock" + "Function",
)


def _run_isolated_import(
    body: str, extra_env: dict | None = None
) -> subprocess.CompletedProcess:
    """Import bitcoinpqc in a subprocess after the given prelude."""
    script = textwrap.dedent(
        f"""
        import sys
        sys.path.insert(0, {str(_PYTHON_ROOT)!r})
        """
    ) + textwrap.dedent(body)
    env = os.environ.copy()
    env.pop("BITCOINPQC_ALLOW" + "_MOCK", None)
    env.pop("LIBBITCOINPQC_PREFIX", None)
    if extra_env:
        env.update(extra_env)
    return subprocess.run(
        [sys.executable, "-c", script],
        cwd=tempfile.gettempdir(),
        env=env,
        capture_output=True,
        text=True,
    )


class TestFailClosedLoad(unittest.TestCase):
    def test_import_without_native_library_raises(self):
        """Import/load with no native library fails hard; never mock."""
        result = _run_isolated_import(
            """
            import ctypes
            import sys

            def _raise_cdll(name, *args, **kwargs):
                raise OSError("native libbitcoinpqc not found: %s" % (name,))

            ctypes.CDLL = _raise_cdll
            try:
                import bitcoinpqc  # noqa: F401
            except Exception as exc:
                print(type(exc).__name__ + ": " + str(exc), file=sys.stderr)
                raise SystemExit(2)
            print("imported_ok", file=sys.stderr)
            raise SystemExit(0)
            """
        )
        combined = (result.stdout or "") + (result.stderr or "")
        self.assertNotIn("using mock", combined.lower(), msg=combined)
        self.assertEqual(
            result.returncode,
            2,
            f"expected import to raise when the native library is missing; got {result.returncode}: {combined}",
        )
        self.assertIn("Failed to load libbitcoinpqc", combined, msg=combined)

    def test_missing_required_symbols_raises(self):
        """A CDLL that loads but lacks bitcoin_pqc_* symbols raises; never mock."""
        result = _run_isolated_import(
            """
            import ctypes
            import sys

            class EmptyLib:
                pass

            def _empty_cdll(name, *args, **kwargs):
                return EmptyLib()

            ctypes.CDLL = _empty_cdll
            try:
                import bitcoinpqc  # noqa: F401
            except Exception as exc:
                print(type(exc).__name__ + ": " + str(exc), file=sys.stderr)
                raise SystemExit(2)
            print("imported_ok", file=sys.stderr)
            raise SystemExit(0)
            """
        )
        combined = (result.stdout or "") + (result.stderr or "")
        self.assertNotIn("using mock", combined.lower(), msg=combined)
        self.assertEqual(
            result.returncode,
            2,
            f"expected import to raise when bitcoin_pqc_* symbols are missing; got {result.returncode}: {combined}",
        )
        self.assertIn("missing required functions", combined, msg=combined)

    def test_system_path_fallback_missing_symbols_raises(self):
        """After system-path CDLL success, missing bitcoin_pqc_* symbols raise."""
        result = _run_isolated_import(
            """
            import ctypes
            import sys

            class EmptyLib:
                pass

            _calls = []

            def _cdll(name, *args, **kwargs):
                _calls.append(str(name))
                if len(_calls) == 1:
                    raise OSError("native libbitcoinpqc not found: %s" % (name,))
                return EmptyLib()

            ctypes.CDLL = _cdll
            try:
                import bitcoinpqc  # noqa: F401
            except Exception as exc:
                print(type(exc).__name__ + ": " + str(exc), file=sys.stderr)
                raise SystemExit(2)
            print("imported_ok", file=sys.stderr)
            raise SystemExit(0)
            """
        )
        combined = (result.stdout or "") + (result.stderr or "")
        self.assertNotIn("using mock", combined.lower(), msg=combined)
        self.assertEqual(
            result.returncode,
            2,
            f"expected import to raise after system-path CDLL without symbols; got {result.returncode}: {combined}",
        )
        self.assertIn("missing required functions", combined, msg=combined)

    def test_skips_library_missing_required_symbols_when_later_candidate_valid(self):
        """A file without bitcoin_pqc_* is skipped when a later C library exists."""
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            bad_dir = tmp_path / "rust-cdylib"
            good_dir = tmp_path / "cmake-c"
            bad_dir.mkdir()
            good_dir.mkdir()
            for name in ("libbitcoinpqc.so", "libbitcoinpqc.dylib", "bitcoinpqc.dll"):
                (bad_dir / name).write_bytes(b"")
                (good_dir / name).write_bytes(b"")
            prefix = os.pathsep.join([str(bad_dir), str(good_dir)])
            extra_env = {
                "LD_LIBRARY_PATH": prefix,
                "DYLD_LIBRARY_PATH": prefix,
                "PATH": prefix + os.pathsep + os.environ.get("PATH", ""),
            }
            result = _run_isolated_import(
                f"""
                import ctypes
                import sys

                class EmptyLib:
                    pass

                class _NativeFn:
                    pass

                class FullLib:
                    def __init__(self):
                        for name in (
                            "bitcoin_pqc_public_key_size",
                            "bitcoin_pqc_secret_key_size",
                            "bitcoin_pqc_signature_size",
                            "bitcoin_pqc_keygen",
                            "bitcoin_pqc_keypair_free",
                            "bitcoin_pqc_sign",
                            "bitcoin_pqc_signature_free",
                            "bitcoin_pqc_verify",
                        ):
                            setattr(self, name, _NativeFn())

                _bad = {str(bad_dir)!r}
                _good = {str(good_dir)!r}

                def _cdll(name, *args, **kwargs):
                    s = str(name)
                    if _good in s:
                        return FullLib()
                    if _bad in s:
                        return EmptyLib()
                    raise OSError("native libbitcoinpqc not found: %s" % (name,))

                ctypes.CDLL = _cdll
                try:
                    import bitcoinpqc
                except Exception as exc:
                    print(type(exc).__name__ + ": " + str(exc), file=sys.stderr)
                    raise SystemExit(2)
                loaded = str(bitcoinpqc.bitcoinpqc._lib_path)
                print("LOADED:" + loaded)
                if _bad in loaded:
                    raise SystemExit(3)
                if _good not in loaded:
                    raise SystemExit(4)
                slash = chr(92)
                roots = [str(p).replace(slash, "/") for p in bitcoinpqc.bitcoinpqc._library_search_roots()]
                cmake_i = next((i for i, p in enumerate(roots) if p.endswith("/build/lib")), -1)
                target_i = next((i for i, p in enumerate(roots) if p.endswith("/target/debug")), -1)
                print("CMAKE_IDX:%d TARGET_IDX:%d" % (cmake_i, target_i))
                if cmake_i < 0 or target_i < 0 or not (cmake_i < target_i):
                    raise SystemExit(5)
                print("imported_ok")
                raise SystemExit(0)
                """,
                extra_env=extra_env,
            )
        combined = (result.stdout or "") + (result.stderr or "")
        self.assertEqual(
            result.returncode,
            0,
            f"expected load to skip the rust cdylib and use the later C lib; got {result.returncode}: {combined}",
        )
        self.assertIn("imported_ok", combined, msg=combined)
        self.assertIn(str(good_dir), combined, msg=combined)
        self.assertNotIn("using mock", combined.lower(), msg=combined)

    def test_only_candidate_missing_required_symbols_raises(self):
        """Fail-closed when the only library file lacks bitcoin_pqc_* symbols."""
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            bad_dir = tmp_path / "rust-cdylib"
            bad_dir.mkdir()
            for name in ("libbitcoinpqc.so", "libbitcoinpqc.dylib", "bitcoinpqc.dll"):
                (bad_dir / name).write_bytes(b"")
            extra_env = {
                "LD_LIBRARY_PATH": str(bad_dir),
                "DYLD_LIBRARY_PATH": str(bad_dir),
                "PATH": str(bad_dir) + os.pathsep + os.environ.get("PATH", ""),
            }
            result = _run_isolated_import(
                f"""
                import ctypes
                import sys

                class EmptyLib:
                    pass

                _bad = {str(bad_dir)!r}

                def _cdll(name, *args, **kwargs):
                    s = str(name)
                    if _bad in s:
                        return EmptyLib()
                    raise OSError("native libbitcoinpqc not found: %s" % (name,))

                ctypes.CDLL = _cdll
                try:
                    import bitcoinpqc
                except Exception as exc:
                    print(type(exc).__name__ + ": " + str(exc), file=sys.stderr)
                    raise SystemExit(2)
                print("imported_ok")
                raise SystemExit(0)
                """,
                extra_env=extra_env,
            )
        combined = (result.stdout or "") + (result.stderr or "")
        self.assertNotEqual(
            result.returncode,
            0,
            f"expected fail-closed when the only candidate lacks C symbols; got {result.returncode}: {combined}",
        )
        self.assertNotIn("imported_ok", combined, msg=combined)
        self.assertIn("missing required functions", combined, msg=combined)
        self.assertNotIn("using mock", combined.lower(), msg=combined)

    def test_libbitcoinpqc_prefix_lib_and_lib64_before_cargo_target(self):
        """LIBBITCOINPQC_PREFIX lib/ and lib64/ are searched before cargo target/."""
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            prefix = tmp_path / "flake-prefix"
            lib_dir = prefix / "lib"
            lib64_dir = prefix / "lib64"
            lib_dir.mkdir(parents=True)
            lib64_dir.mkdir()
            for name in ("libbitcoinpqc.so", "libbitcoinpqc.dylib", "bitcoinpqc.dll"):
                (lib_dir / name).write_bytes(b"")
            extra_env = {
                "LIBBITCOINPQC_PREFIX": str(prefix),
                "LD_LIBRARY_PATH": "",
                "DYLD_LIBRARY_PATH": "",
            }
            result = _run_isolated_import(
                f"""
                import ctypes
                import sys

                class _NativeFn:
                    pass

                class FullLib:
                    def __init__(self):
                        for name in (
                            "bitcoin_pqc_public_key_size",
                            "bitcoin_pqc_secret_key_size",
                            "bitcoin_pqc_signature_size",
                            "bitcoin_pqc_keygen",
                            "bitcoin_pqc_keypair_free",
                            "bitcoin_pqc_sign",
                            "bitcoin_pqc_signature_free",
                            "bitcoin_pqc_verify",
                        ):
                            setattr(self, name, _NativeFn())

                _prefix_lib = {str(lib_dir)!r}

                def _cdll(name, *args, **kwargs):
                    s = str(name)
                    if _prefix_lib in s:
                        return FullLib()
                    raise OSError("native libbitcoinpqc not found: %s" % (name,))

                ctypes.CDLL = _cdll
                try:
                    import bitcoinpqc
                except Exception as exc:
                    print(type(exc).__name__ + ": " + str(exc), file=sys.stderr)
                    raise SystemExit(2)
                loaded = str(bitcoinpqc.bitcoinpqc._lib_path)
                print("LOADED:" + loaded)
                if _prefix_lib not in loaded:
                    raise SystemExit(4)
                slash = chr(92)
                roots = [str(p).replace(slash, "/") for p in bitcoinpqc.bitcoinpqc._library_search_roots()]
                prefix_lib = {str(lib_dir)!r}.replace(slash, "/")
                prefix_lib64 = {str(lib64_dir)!r}.replace(slash, "/")
                lib_i = next((i for i, p in enumerate(roots) if p == prefix_lib), -1)
                lib64_i = next((i for i, p in enumerate(roots) if p == prefix_lib64), -1)
                target_i = next((i for i, p in enumerate(roots) if p.endswith("/target/debug")), -1)
                print("PREFIX_LIB_IDX:%d PREFIX_LIB64_IDX:%d TARGET_IDX:%d" % (lib_i, lib64_i, target_i))
                if lib_i < 0 or lib64_i < 0 or target_i < 0:
                    raise SystemExit(5)
                if not (lib_i < target_i and lib64_i < target_i):
                    raise SystemExit(6)
                if not (lib_i < lib64_i):
                    raise SystemExit(7)
                print("imported_ok")
                raise SystemExit(0)
                """,
                extra_env=extra_env,
            )
        combined = (result.stdout or "") + (result.stderr or "")
        self.assertEqual(
            result.returncode,
            0,
            f"expected load from LIBBITCOINPQC_PREFIX/lib with empty LD_LIBRARY_PATH; got {result.returncode}: {combined}",
        )
        self.assertIn("imported_ok", combined, msg=combined)
        self.assertIn(str(lib_dir), combined, msg=combined)
        self.assertNotIn("using mock", combined.lower(), msg=combined)

    def test_run_tests_sh_does_not_treat_cargo_target_as_c_library(self):
        """run_tests.sh must not treat cargo target/ as the C library success path."""
        script = (_PYTHON_ROOT / "run_tests.sh").read_text(encoding="utf-8")
        self.assertIn("../build/lib", script)
        self.assertNotIn("Found library at ../target/debug", script)
        self.assertNotIn("Found library at ../target/release", script)

    def test_run_tests_sh_prepends_libbitcoinpqc_prefix_lib(self):
        """run_tests.sh prepends $LIBBITCOINPQC_PREFIX/lib to loader paths when set."""
        script = (_PYTHON_ROOT / "run_tests.sh").read_text(encoding="utf-8")
        self.assertIn("LIBBITCOINPQC_PREFIX", script)
        self.assertIn("${LIBBITCOINPQC_PREFIX}/lib", script)
        self.assertIn("LD_LIBRARY_PATH", script)
        self.assertIn("DYLD_LIBRARY_PATH", script)
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            prefix = tmp_path / "flake-prefix"
            lib_dir = prefix / "lib"
            lib64_dir = prefix / "lib64"
            lib_dir.mkdir(parents=True)
            lib64_dir.mkdir()
            (lib_dir / "libbitcoinpqc.so").write_bytes(b"")
            (lib_dir / "libbitcoinpqc.dylib").write_bytes(b"")
            env = os.environ.copy()
            env["LIBBITCOINPQC_PREFIX"] = str(prefix)
            env["BITCOINPQC_RUN_TESTS_PRINT_LOADER_ENV"] = "1"
            env.pop("LD_LIBRARY_PATH", None)
            env.pop("DYLD_LIBRARY_PATH", None)
            result = subprocess.run(
                ["bash", "./run_tests.sh"],
                cwd=str(_PYTHON_ROOT),
                env=env,
                capture_output=True,
                text=True,
            )
        combined = (result.stdout or "") + (result.stderr or "")
        self.assertEqual(
            result.returncode,
            0,
            f"expected run_tests.sh to export prefix lib dirs; got {result.returncode}: {combined}",
        )
        ld_lines = [
            line for line in combined.splitlines() if line.startswith("LD_LIBRARY_PATH=")
        ]
        dyld_lines = [
            line
            for line in combined.splitlines()
            if line.startswith("DYLD_LIBRARY_PATH=")
        ]
        self.assertTrue(ld_lines, msg=combined)
        self.assertTrue(dyld_lines, msg=combined)

        def _dirs(line: str) -> list[str]:
            _, _, value = line.partition("=")
            return [part for part in value.split(":") if part]

        ld_dirs = _dirs(ld_lines[0])
        dyld_dirs = _dirs(dyld_lines[0])
        self.assertIn(str(lib_dir), ld_dirs, msg=combined)
        self.assertIn(str(lib64_dir), ld_dirs, msg=combined)
        self.assertLess(
            ld_dirs.index(str(lib_dir)),
            ld_dirs.index(str(lib64_dir)),
            msg=combined,
        )
        self.assertIn(str(lib_dir), dyld_dirs, msg=combined)
        self.assertIn(str(lib64_dir), dyld_dirs, msg=combined)

    def test_system_fallback_calls_ctypes_util_find_library(self):
        """System fallback must call ctypes.util.find_library('bitcoinpqc')."""
        result = _run_isolated_import(
            """
            import ctypes
            import ctypes.util
            import sys

            _find_calls = []

            def _find(name):
                _find_calls.append(str(name))
                return None

            ctypes.util.find_library = _find

            def _raise_cdll(name, *args, **kwargs):
                raise OSError("native libbitcoinpqc not found: %s" % (name,))

            ctypes.CDLL = _raise_cdll
            try:
                import bitcoinpqc  # noqa: F401
            except Exception as exc:
                print("FIND_CALLS:" + ",".join(_find_calls))
                print(type(exc).__name__ + ": " + str(exc), file=sys.stderr)
                raise SystemExit(2)
            print("imported_ok", file=sys.stderr)
            raise SystemExit(0)
            """
        )
        combined = (result.stdout or "") + (result.stderr or "")
        self.assertEqual(
            result.returncode,
            2,
            f"expected import to raise; got {result.returncode}: {combined}",
        )
        self.assertIn("FIND_CALLS:bitcoinpqc", combined, msg=combined)

    def test_system_fallback_probes_so_and_dylib_sonames(self):
        """System fallback must probe real .so/.dylib sonames, not bare names only."""
        result = _run_isolated_import(
            """
            import ctypes
            import ctypes.util
            import sys

            ctypes.util.find_library = lambda name: None
            _calls = []

            def _cdll(name, *args, **kwargs):
                s = str(name)
                if "/" not in s and "\\\\" not in s:
                    print("FALLBACK:" + s)
                    _calls.append(s)
                raise OSError("native libbitcoinpqc not found: %s" % (s,))

            ctypes.CDLL = _cdll
            try:
                import bitcoinpqc  # noqa: F401
            except Exception:
                print("CALLS:" + "|".join(_calls))
                raise SystemExit(2)
            print("imported_ok")
            raise SystemExit(0)
            """
        )
        combined = (result.stdout or "") + (result.stderr or "")
        self.assertEqual(
            result.returncode,
            2,
            f"expected import to raise; got {result.returncode}: {combined}",
        )
        self.assertTrue(
            "FALLBACK:libbitcoinpqc.so" in combined
            or "FALLBACK:libbitcoinpqc.dylib" in combined,
            msg=combined,
        )

    def test_system_fallback_skips_missing_symbols_then_loads_later_soname(self):
        """Required-symbol check happens inside the system-fallback loop."""
        result = _run_isolated_import(
            """
            import ctypes
            import ctypes.util
            import sys

            ctypes.util.find_library = lambda name: None

            class EmptyLib:
                pass

            class _NativeFn:
                pass

            class FullLib:
                def __init__(self):
                    for name in (
                        "bitcoin_pqc_public_key_size",
                        "bitcoin_pqc_secret_key_size",
                        "bitcoin_pqc_signature_size",
                        "bitcoin_pqc_keygen",
                        "bitcoin_pqc_keypair_free",
                        "bitcoin_pqc_sign",
                        "bitcoin_pqc_signature_free",
                        "bitcoin_pqc_verify",
                    ):
                        setattr(self, name, _NativeFn())

            _calls = []

            def _cdll(name, *args, **kwargs):
                s = str(name)
                _calls.append(s)
                print("CDLL:" + s)
                if "/" in s or "\\\\" in s:
                    return EmptyLib()
                if s.endswith(".so") or s.endswith(".dylib") or s.endswith(".dll"):
                    return FullLib()
                return EmptyLib()

            ctypes.CDLL = _cdll
            try:
                import bitcoinpqc
            except Exception as exc:
                print("CALLS:" + "|".join(_calls), file=sys.stderr)
                print(type(exc).__name__ + ": " + str(exc), file=sys.stderr)
                raise SystemExit(2)
            loaded = str(bitcoinpqc.bitcoinpqc._lib_path)
            print("LOADED:" + loaded)
            print("CALLS:" + "|".join(_calls))
            if loaded.endswith(".so") or loaded.endswith(".dylib") or loaded.endswith(".dll"):
                print("imported_ok")
                raise SystemExit(0)
            raise SystemExit(4)
            """
        )
        combined = (result.stdout or "") + (result.stderr or "")
        self.assertEqual(
            result.returncode,
            0,
            f"expected later soname with symbols to load; got {result.returncode}: {combined}",
        )
        self.assertIn("imported_ok", combined, msg=combined)

    def test_python_package_files_contain_zero_mock_symbols(self):
        """Wheel/sdist python package files contain zero mock fallback symbols."""
        python_root = _PYTHON_ROOT
        scan_roots = [
            python_root / "bitcoinpqc",
            python_root / "examples",
            python_root / "p2mr",
            python_root / "tests",
            python_root / "setup.py",
            python_root / "run_tests.sh",
            python_root / "MANIFEST.in",
            python_root / "README.md",
        ]
        hits = []
        for root in scan_roots:
            if not root.exists():
                continue
            files = [root] if root.is_file() else [p for p in root.rglob("*") if p.is_file()]
            for path in files:
                if path.suffix not in {".py", ".sh", ".in", ".md"} and path.name != "run_tests.sh":
                    continue
                text = path.read_text(encoding="utf-8", errors="replace")
                for token in _FORBIDDEN:
                    if token in text:
                        rel = path.relative_to(python_root)
                        hits.append(f"{rel}: {token}")
        self.assertEqual(hits, [], f"mock symbols must not ship: {hits}")


if __name__ == "__main__":
    unittest.main()
