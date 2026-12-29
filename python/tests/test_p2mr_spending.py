"""BIP 360 P2MR spending fixtures: parse and count only.

Python does not implement sighash or VerifyScript. These tests load
tests/vectors/p2mr/fixtures/p2mr_spending.json and check version, group
counts, named invalid ids, and merkle/control material against the
matching construction vectors.
"""

from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path
from typing import Any, Dict, List

sys.path.insert(0, str(Path(__file__).parent.parent))

from p2mr.p2mr import default_fixtures_dir  # noqa: E402

INVALID_IDS = [
    "p2mr_spend_invalid_signature",
    "p2mr_spend_tampered_merkle_path",
    "p2mr_spend_control_byte_low_bit_zero",
    "p2mr_spend_single_witness_element",
    "p2mr_spend_two_elements_ending_in_annex",
    "p2mr_spend_control_block_too_deep",
    "p2mr_spend_empty_witness",
    "p2mr_spend_empty_control_block",
    "p2mr_spend_control_block_bad_length",
    "p2mr_spend_undefined_hash_type",
    "p2mr_spend_depth_zero_missing_signature",
]

NAMED_TREES = [
    "p2mr_different_version_leaves",
]


class TestP2mrSpending(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.fixtures = Path(default_fixtures_dir())
        cls.spending_path = cls.fixtures / "p2mr_spending.json"
        cls.construction_path = cls.fixtures / "p2mr_construction.json"

    def _load_spending(self) -> Dict[str, Any]:
        self.assertTrue(
            self.spending_path.is_file(),
            f"missing {self.spending_path}",
        )
        with self.spending_path.open(encoding="utf-8") as f:
            return json.load(f)

    def _load_construction(self) -> Dict[str, Any]:
        self.assertTrue(
            self.construction_path.is_file(),
            f"missing {self.construction_path}",
        )
        with self.construction_path.open(encoding="utf-8") as f:
            return json.load(f)

    def _input_spending_rows(self, data: Dict[str, Any]) -> List[Dict[str, Any]]:
        groups = data.get("scriptPathSpending") or []
        rows: List[Dict[str, Any]] = []
        for group in groups:
            rows.extend(group.get("inputSpending") or [])
        return rows

    def test_p2mr_spending_json_exists(self) -> None:
        """Living spending fixture is tests/vectors/p2mr/fixtures/p2mr_spending.json."""
        self.assertTrue(
            self.spending_path.is_file(),
            f"missing {self.spending_path}",
        )

    def test_p2mr_spending_version_and_counts(self) -> None:
        data = self._load_spending()
        self.assertEqual(data.get("version"), 1)

        groups = data.get("scriptPathSpending")
        self.assertIsInstance(groups, list)
        self.assertEqual(len(groups), 3, "expected 3 valid scriptPathSpending groups")

        rows = self._input_spending_rows(data)
        self.assertEqual(len(rows), 12, "expected 12 valid inputSpending rows")
        for row in rows:
            self.assertIn("given", row)
            self.assertIn("intermediary", row)
            self.assertIn("expected", row)
            self.assertIsInstance(row["expected"].get("witness"), list)

        invalid = data.get("invalidSpending")
        self.assertIsInstance(invalid, list)
        self.assertEqual(len(invalid), 11, "expected 11 invalidSpending ids")

    def test_invalid_spending_named_ids(self) -> None:
        data = self._load_spending()
        ids = [row.get("id") for row in data.get("invalidSpending") or []]
        self.assertEqual(ids, INVALID_IDS)

    def test_named_trees_match_construction(self) -> None:
        """scriptTree / merkle / control for named trees match construction fixtures."""
        spending = self._load_spending()
        construction = self._load_construction()
        self.assertEqual(construction.get("version"), 1)

        vectors = {v["id"]: v for v in construction.get("test_vectors") or []}
        rows = self._input_spending_rows(spending)

        for name in NAMED_TREES:
            self.assertIn(name, vectors, f"missing construction vector {name}")
            cons = vectors[name]
            spend = next(
                (r for r in rows if name in str(r.get("comment") or "")),
                None,
            )
            self.assertIsNotNone(spend, f"no spending row comment names {name}")
            assert spend is not None

            self.assertEqual(spend["given"]["scriptTree"], cons["given"]["scriptTree"])
            self.assertEqual(
                spend["intermediary"]["merkleRoot"],
                cons["intermediary"]["merkleRoot"],
            )

            leaf_id = spend["given"]["leafId"]
            self.assertEqual(
                spend["intermediary"]["leafHash"],
                cons["intermediary"]["leafHashes"][leaf_id],
            )
            self.assertEqual(
                spend["intermediary"]["controlBlock"],
                cons["expected"]["scriptPathControlBlocks"][leaf_id],
            )


if __name__ == "__main__":
    unittest.main()
