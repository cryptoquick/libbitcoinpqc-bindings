import * as fs from "fs";
import * as path from "path";

const FIXTURES = path.join(
  __dirname,
  "../../tests/vectors/p2mr/fixtures"
);

const INVALID_IDS = [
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
];

const NAMED_TREES = [
  "p2mr_different_version_leaves",
];

function loadFixture(name: string): any {
  const raw = fs.readFileSync(path.join(FIXTURES, name), "utf8");
  return JSON.parse(raw);
}

function constructionVector(construction: any, id: string): any {
  const v = (construction.test_vectors || []).find((t: any) => t.id === id);
  expect(v).toBeDefined();
  return v;
}

function spendingRowForNamedTree(rows: any[], name: string): any {
  const row = rows.find((r: any) => String(r.comment || "").includes(name));
  expect(row).toBeDefined();
  return row;
}

describe("P2MR spending vectors", () => {
  test("p2mr_spending.json version and counts", () => {
    const data = loadFixture("p2mr_spending.json");
    expect(data.version).toBe(1);

    const groups = data.scriptPathSpending;
    expect(Array.isArray(groups)).toBe(true);
    expect(groups.length).toBe(3);

    const inputRows = groups.flatMap((g: any) => g.inputSpending || []);
    expect(inputRows.length).toBe(12);
    for (const row of inputRows) {
      expect(row.given).toBeDefined();
      expect(row.intermediary).toBeDefined();
      expect(row.expected).toBeDefined();
      expect(Array.isArray(row.expected.witness)).toBe(true);
    }

    const invalid = data.invalidSpending;
    expect(Array.isArray(invalid)).toBe(true);
    expect(invalid.length).toBe(11);
  });

  test("invalidSpending named ids", () => {
    const data = loadFixture("p2mr_spending.json");
    const ids = (data.invalidSpending || []).map((row: any) => row.id);
    expect(ids).toEqual(INVALID_IDS);
  });

  test("named trees match p2mr_construction.json", () => {
    const spending = loadFixture("p2mr_spending.json");
    const construction = loadFixture("p2mr_construction.json");
    expect(construction.version).toBe(1);

    const inputRows = (spending.scriptPathSpending || []).flatMap(
      (g: any) => g.inputSpending || []
    );

    for (const name of NAMED_TREES) {
      const cons = constructionVector(construction, name);
      const spend = spendingRowForNamedTree(inputRows, name);

      expect(spend.given.scriptTree).toEqual(cons.given.scriptTree);
      expect(spend.intermediary.merkleRoot).toBe(cons.intermediary.merkleRoot);

      const leafId = spend.given.leafId;
      expect(spend.intermediary.leafHash).toBe(
        cons.intermediary.leafHashes[leafId]
      );
      expect(spend.intermediary.controlBlock).toBe(
        cons.expected.scriptPathControlBlocks[leafId]
      );
    }
  });
});
