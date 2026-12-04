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
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent))

from p2mr.p2mr import (  # noqa: E402
    BIP360_tests,
    default_fixtures_dir,
    run_single_test,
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
        for i, v in enumerate(vectors):
            if not run_single_test(v, i + 1):
                failed.append(v.get("id", str(i)))
        self.assertEqual(failed, [], f"failed vectors in {path.name}: {failed}")

    def test_p2mr_construction_json(self) -> None:
        """Classic construction vectors (full expected-value checks)."""
        self._run_fixture(self.construction)

    def test_p2mr_pqc_construction_json(self) -> None:
        """PQC construction vectors (same full checks as classic)."""
        self._run_fixture(self.pqc)

    def test_bip360_tests_helper(self) -> None:
        self.assertEqual(BIP360_tests(str(self.construction)), 0)
        self.assertEqual(BIP360_tests(str(self.pqc)), 0)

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

            self.assertGreater(
                BIP360_tests(str(tampered_path)),
                0,
                "BIP360_tests must count a scriptPubKey mismatch as a failure",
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
