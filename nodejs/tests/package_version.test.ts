import { readFileSync } from "fs";
import path from "path";

import { Algorithm, publicKeySize } from "../src";

describe("shipping package version", () => {
  test("consumer package version is 0.5.0", () => {
    const pkgPath = path.join(__dirname, "..", "package.json");
    const pkg = JSON.parse(readFileSync(pkgPath, "utf8")) as {
      name: string;
      version: string;
    };
    console.log(`node bitcoinpqc ${pkg.version}`);
    expect(pkg.name).toBe("bitcoinpqc");
    expect(pkg.version).toBe("0.5.0");
    expect(publicKeySize(Algorithm.SECP256K1_SCHNORR)).toBe(32);
  });
});
