import { spawnSync } from "child_process";
import { existsSync } from "fs";
import path from "path";

const NODEJS_ROOT = path.join(__dirname, "..");
const SPX_NAMESPACE_HEADER = path.join(
  NODEJS_ROOT,
  "src",
  "c_sources",
  "spx_namespace.h"
);

function findAddon(): string {
  const candidates = [
    path.join(NODEJS_ROOT, "build", "Release", "bitcoinpqc.node"),
    path.join(NODEJS_ROOT, "build", "Debug", "bitcoinpqc.node"),
  ];
  for (const candidate of candidates) {
    if (existsSync(candidate)) {
      return candidate;
    }
  }
  throw new Error(
    "bitcoinpqc.node not found under build/Release or build/Debug"
  );
}

function symbolName(nmLine: string): string {
  const parts = nmLine.trim().split(/\s+/);
  if (parts.length === 0) {
    return "";
  }
  return parts[parts.length - 1].replace(/^_/, "").split("@")[0];
}

function isUnprefixedCryptoSign(name: string): boolean {
  if (!name || name.startsWith("bitcoin_pqc_spx_")) {
    return false;
  }
  return name === "crypto_sign" || name.startsWith("crypto_sign_");
}

describe("SPHINCS namespace on bitcoinpqc.node", () => {
  test("Node C tree has src/c_sources/spx_namespace.h", () => {
    expect(existsSync(SPX_NAMESPACE_HEADER)).toBe(true);
  });

  test("nm -D --defined-only lists no unprefixed crypto_sign_ symbols", () => {
    const addon = findAddon();
    const result = spawnSync("nm", ["-D", "--defined-only", addon], {
      encoding: "utf8",
    });

    if (result.error) {
      throw new Error(`nm failed to start: ${result.error.message}`);
    }
    if (result.status !== 0) {
      throw new Error(
        `nm -D --defined-only ${addon} exited ${String(result.status)}: ${
          result.stderr || result.stdout
        }`
      );
    }

    const unprefixed = [
      ...new Set(
        (result.stdout || "")
          .split("\n")
          .map(symbolName)
          .filter(isUnprefixedCryptoSign)
      ),
    ].sort();

    if (unprefixed.length > 0) {
      throw new Error(
        `unprefixed crypto_sign_ present: ${unprefixed.join(", ")}`
      );
    }
  });
});
