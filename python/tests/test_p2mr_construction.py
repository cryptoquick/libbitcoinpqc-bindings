"""BIP 360 P2MR construction e2e against living vectors under tests/vectors/p2mr/.

Both `p2mr_construction.json` and `p2mr_pqc_construction.json` get the same full
expected-value checks (leaf hashes, merkle root, scriptPubKey, address, control
blocks / leafVersion).
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent))

from p2mr.p2mr import (  # noqa: E402
    BIP360_tests,
    default_fixtures_dir,
    h2b,
    run_single_test,
    tapleaf_hash,
)


class TestP2mrConstruction(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.fixtures = Path(default_fixtures_dir())
        cls.construction = cls.fixtures / "p2mr_construction.json"
        cls.pqc = cls.fixtures / "p2mr_pqc_construction.json"
        assert cls.construction.is_file(), f"missing {cls.construction}"
        assert cls.pqc.is_file(), f"missing {cls.pqc}"

    def _run_fixture(self, path: Path) -> None:
        with path.open(encoding="utf-8") as f:
            data = json.load(f)
        self.assertEqual(data.get("version"), 1)
        vectors = data["test_vectors"]
        self.assertGreater(len(vectors), 0)
        failed = []
        buf = StringIO()
        with redirect_stdout(buf), redirect_stderr(buf):
            for i, v in enumerate(vectors):
                if not run_single_test(v, i + 1):
                    failed.append(v.get("id", str(i)))
        self.assertEqual(
            failed,
            [],
            f"failed vectors in {path.name}: {failed}\n{buf.getvalue()}",
        )

    def test_p2mr_construction_json(self) -> None:
        """Classic construction vectors (full expected-value checks)."""
        self._run_fixture(self.construction)

    def test_p2mr_pqc_construction_json(self) -> None:
        """PQC construction vectors (same full checks as classic)."""
        self._run_fixture(self.pqc)

    def test_bip360_tests_helper(self) -> None:
        buf = StringIO()
        with redirect_stdout(buf), redirect_stderr(buf):
            construction_failures = BIP360_tests(str(self.construction))
            pqc_failures = BIP360_tests(str(self.pqc))
        self.assertEqual(construction_failures, 0)
        self.assertEqual(pqc_failures, 0)
        self.assertNotIn(
            "FAILED 'p2mr_single_leaf_script_tree'",
            buf.getvalue(),
        )

    def test_single_leaf_script_pubkey_is_op2_push32_tapleaf_root(self) -> None:
        """Living BIP 360 scriptPubKey is OP_2 || PUSH32 || tapleaf root (ends 0x2b).

        The last byte is merkle_root[-1], not a second PUSH32 (0x20) and not
        leafVersion 192 (0xc0). bitcoin/bips bip-0360 p2mr_construction.json
        and tests/vectors/p2mr/fixtures/p2mr_construction.json both use
        ...adc8bf2b.
        """
        with self.construction.open(encoding="utf-8") as f:
            data = json.load(f)
        vec = next(
            v
            for v in data["test_vectors"]
            if v["id"] == "p2mr_single_leaf_script_tree"
        )
        tree = vec["given"]["scriptTree"]
        merkle = vec["intermediary"]["merkleRoot"]
        spk = vec["expected"]["scriptPubKey"]
        leaf_ver = tree["leafVersion"]
        derived_leaf = tapleaf_hash(h2b(tree["script"]), leaf_ver)

        self.assertEqual(leaf_ver, 192)
        self.assertEqual(derived_leaf.hex(), merkle)
        self.assertEqual(
            merkle,
            "c525714a7f49c28aedbbba78c005931a81c234b2f6c99a73e4d06082adc8bf2b",
        )
        self.assertEqual(spk, "5220" + merkle)
        raw = bytes.fromhex(spk)
        self.assertEqual(raw[0], 0x52)
        self.assertEqual(raw[1], 0x20)
        self.assertEqual(raw[2:], derived_leaf)
        self.assertEqual(raw[-1], 0x2b)
        self.assertNotEqual(raw[-1], 0x20)
        self.assertNotEqual(raw[-1], leaf_ver)

        buf = StringIO()
        with redirect_stdout(buf), redirect_stderr(buf):
            ok = run_single_test(vec, 1)
        self.assertTrue(ok, buf.getvalue())
        self.assertNotIn("FAILED", buf.getvalue())

    def test_construction_cli_exits_nonzero_on_mismatch(self) -> None:
        """A construction expected-value mismatch is process exit 1, not 0."""
        with self.construction.open(encoding="utf-8") as f:
            data = json.load(f)

        flipped = False
        for v in data.get("test_vectors") or []:
            if v.get("id") != "p2mr_single_leaf_script_tree":
                continue
            expected = v.get("expected") or {}
            spk = expected.get("scriptPubKey") or expected.get("script_pubkey")
            self.assertTrue(spk, "single-leaf vector has no scriptPubKey to tamper")
            last = "0" if spk[-1] != "0" else "1"
            tampered = spk[:-1] + last
            if "scriptPubKey" in expected:
                expected["scriptPubKey"] = tampered
            if "script_pubkey" in expected:
                expected["script_pubkey"] = tampered
            flipped = True
            break
        self.assertTrue(flipped, "p2mr_single_leaf_script_tree missing from fixture")

        with tempfile.TemporaryDirectory() as tmp:
            tampered_path = Path(tmp) / "p2mr_construction.json"
            tampered_path.write_text(json.dumps(data), encoding="utf-8")

            buf = StringIO()
            with redirect_stdout(buf), redirect_stderr(buf):
                helper_failures = BIP360_tests(str(tampered_path))
            captured = buf.getvalue()
            self.assertGreater(
                helper_failures,
                0,
                "BIP360_tests must count a scriptPubKey mismatch as a failure",
            )
            self.assertIn("FAILED 'p2mr_single_leaf_script_tree'", captured)
            self.assertIn(
                "derived=5220c525714a7f49c28aedbbba78c005931a81c234b2f6c99a73e4d06082adc8bf2b",
                captured,
            )
            self.assertIn(
                "expected=5220c525714a7f49c28aedbbba78c005931a81c234b2f6c99a73e4d06082adc8bf20",
                captured,
            )

            python_root = Path(__file__).resolve().parent.parent
            env = os.environ.copy()
            old = env.get("PYTHONPATH", "")
            env["PYTHONPATH"] = str(python_root) + (
                os.pathsep + old if old else ""
            )
            proc = subprocess.run(
                [sys.executable, "-m", "p2mr.p2mr", str(tampered_path)],
                cwd=str(python_root),
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(
                proc.returncode,
                1,
                "living python -m p2mr.p2mr must exit 1 on mismatch:\n"
                f"{proc.stdout}\n{proc.stderr}",
            )


if __name__ == "__main__":
    unittest.main()
