import { execSync } from "child_process";
import {
  existsSync,
  readdirSync,
  readFileSync,
  statSync,
} from "fs";
import path from "path";
import * as bitcoinpqc from "../src";

const NODEJS_ROOT = path.join(__dirname, "..");

const FORBIDDEN = [
  "MockBitcoinPqcNative",
  "setLibraryForTesting",
  "addonOrMock",
  "mock_bitcoinpqc",
];

function walkFiles(dir: string): string[] {
  if (!existsSync(dir)) {
    return [];
  }
  const out: string[] = [];
  for (const name of readdirSync(dir)) {
    const abs = path.join(dir, name);
    const st = statSync(abs);
    if (st.isDirectory()) {
      out.push(...walkFiles(abs));
    } else {
      out.push(abs);
    }
  }
  return out;
}

function collectHits(label: string, absPath: string): string[] {
  const hits: string[] = [];
  const rel = path.relative(NODEJS_ROOT, absPath);
  for (const needle of FORBIDDEN) {
    if (rel.includes(needle) || path.basename(absPath).includes(needle)) {
      hits.push(`${label} filename ${rel} contains ${needle}`);
    }
  }
  if (!existsSync(absPath) || statSync(absPath).isDirectory()) {
    return hits;
  }
  const text = readFileSync(absPath, "utf8");
  for (const needle of FORBIDDEN) {
    if (text.includes(needle)) {
      hits.push(`${label} ${rel} contains ${needle}`);
    }
  }
  return hits;
}

function pathsFromPackJsonValue(packed: unknown): string[] {
  const packEntries = Array.isArray(packed)
    ? packed
    : packed && typeof packed === "object"
      ? Object.values(packed as Record<string, unknown>)
      : [];
  if (packEntries.length === 0) {
    return [];
  }
  const first = packEntries[0] as { files?: Array<{ path?: unknown }> };
  return (first.files || [])
    .map((f) => (f && typeof f.path === "string" ? f.path : ""))
    .filter((p) => p.length > 0);
}

function pathsFromPathFields(stdout: string): string[] {
  const paths: string[] = [];
  const re = /"path"\s*:\s*"((?:\\.|[^"\\])*)"/g;
  let match: RegExpExecArray | null;
  while ((match = re.exec(stdout)) !== null) {
    paths.push(match[1].replace(/\\"/g, '"').replace(/\\\\/g, "\\"));
  }
  return paths;
}

/**
 * npm 10.9.9 still prints prepare stdout (e.g. "Syncing C source files...")
 * before --json even with --ignore-scripts. Do not JSON.parse the whole stdout.
 */
function packedFilePathsFromStdout(stdout: string): string[] {
  const slices: string[] = [];
  const arrayAt = stdout.indexOf("[");
  if (arrayAt >= 0) {
    slices.push(stdout.slice(arrayAt));
  }
  const objectAt = stdout.indexOf("{");
  if (objectAt >= 0) {
    slices.push(stdout.slice(objectAt));
  }
  for (const slice of slices) {
    try {
      const paths = pathsFromPackJsonValue(JSON.parse(slice) as unknown);
      if (paths.length > 0) {
        return paths;
      }
    } catch {
      // prepare logs may contain [ or { before the listing
    }
  }
  return pathsFromPathFields(stdout);
}

describe("shipping pack has no mock crypto", () => {
  test("public API does not export setLibraryForTesting", () => {
    expect(bitcoinpqc).not.toHaveProperty("setLibraryForTesting");
  });

  test("mock_bitcoinpqc_addon.cc is not in the tree", () => {
    expect(
      existsSync(path.join(NODEJS_ROOT, "src", "native", "mock_bitcoinpqc_addon.cc"))
    ).toBe(false);
  });

  test("pack listing parser skips prepare prefix", () => {
    const listing = JSON.stringify([
      {
        files: [
          { path: "dist/index.js" },
          { path: "src/native/bitcoinpqc_addon.cc" },
        ],
      },
    ]);
    const prefixed = `Syncing C source files from libbitcoinpqc submodule...\n${listing}`;
    expect(() => JSON.parse(prefixed)).toThrow(/not valid JSON|Unexpected token/);
    expect(packedFilePathsFromStdout(prefixed)).toEqual([
      "dist/index.js",
      "src/native/bitcoinpqc_addon.cc",
    ]);
    const mockListing = `Syncing C prefix\n${JSON.stringify([
      { files: [{ path: "src/native/mock_bitcoinpqc_addon.cc" }] },
    ])}`;
    expect(
      packedFilePathsFromStdout(mockListing).some((p) =>
        FORBIDDEN.some((needle) => p.includes(needle))
      )
    ).toBe(true);
  });

  test("npm pack files and shipping sources contain zero mock symbols", () => {
    const packedStdout = execSync("npm pack --dry-run --ignore-scripts --json", {
      cwd: NODEJS_ROOT,
      encoding: "utf8",
    });
    const packPaths = packedFilePathsFromStdout(packedStdout);
    expect(packPaths.length).toBeGreaterThan(0);

    const hits: string[] = [];

    for (const rel of packPaths) {
      for (const needle of FORBIDDEN) {
        if (rel.includes(needle)) {
          hits.push(`pack filename ${rel} contains ${needle}`);
        }
      }
      const abs = path.join(NODEJS_ROOT, rel);
      if (existsSync(abs) && statSync(abs).isFile()) {
        hits.push(...collectHits("pack", abs));
      }
    }

    const extraScan = [
      path.join(NODEJS_ROOT, "src", "library.ts"),
      path.join(NODEJS_ROOT, "src", "index.ts"),
      ...walkFiles(path.join(NODEJS_ROOT, "src", "native")),
      ...walkFiles(path.join(NODEJS_ROOT, "dist")),
    ];
    for (const abs of extraScan) {
      hits.push(...collectHits("source", abs));
    }

    expect(hits).toEqual([]);
  });
});
