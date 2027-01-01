import { spawnSync } from "child_process";
import {
  chmodSync,
  cpSync,
  existsSync,
  mkdtempSync,
  readdirSync,
  rmSync,
  statSync,
} from "fs";
import os from "os";
import path from "path";

const NODEJS_ROOT = path.join(__dirname, "..");
const REPO_ROOT = path.join(NODEJS_ROOT, "..");
const SCRIPT = path.join(NODEJS_ROOT, "scripts", "sync-c-sources.sh");
const C_SOURCES = path.join(NODEJS_ROOT, "src", "c_sources");
const SPX_HEADER = path.join(C_SOURCES, "spx_namespace.h");
const VENDOR_SECP = path.join(REPO_ROOT, "wasm", "vendor", "secp256k1");

function chmodTree(root: string, dirMode: number, fileMode: number): void {
  const st = statSync(root);
  if (st.isDirectory()) {
    chmodSync(root, dirMode);
    for (const name of readdirSync(root)) {
      chmodTree(path.join(root, name), dirMode, fileMode);
    }
  } else {
    chmodSync(root, fileMode);
  }
}

function makeWritable(root: string): void {
  const st = statSync(root);
  chmodSync(root, (st.mode & 0o777) | 0o200);
  if (st.isDirectory()) {
    for (const name of readdirSync(root)) {
      makeWritable(path.join(root, name));
    }
  }
}

function secpSource(): string {
  const envSrc = process.env.SECP256K1_SRC;
  if (envSrc && existsSync(path.join(envSrc, "src", "secp256k1.c"))) {
    return path.resolve(envSrc);
  }
  if (existsSync(path.join(VENDOR_SECP, "src", "secp256k1.c"))) {
    return path.resolve(VENDOR_SECP);
  }
  throw new Error(
    "no secp256k1 source: set SECP256K1_SRC or vendor wasm/vendor/secp256k1"
  );
}

describe("sync-c-sources.sh second run against read-only secp copy", () => {
  test(
    "second sync does not Permission denied and leaves spx_namespace.h",
    () => {
      const src = secpSource();
      const tmp = mkdtempSync(path.join(os.tmpdir(), "secp-readonly-copy-"));
      const copy = path.join(tmp, "secp256k1");
      if (copy.startsWith("/nix/store/") || src === copy) {
        throw new Error("refusing to chmod live Nix store or secp source in place");
      }

      cpSync(src, copy, { recursive: true });
      makeWritable(copy);
      chmodTree(copy, 0o555, 0o444);

      if (existsSync(C_SOURCES)) {
        makeWritable(C_SOURCES);
      }

      const env = { ...process.env, SECP256K1_SRC: copy };
      const run = () =>
        spawnSync("bash", [SCRIPT], {
          cwd: NODEJS_ROOT,
          encoding: "utf8",
          env,
        });

      let firstOut = "";
      let secondOut = "";
      let firstStatus: number | null = null;
      let secondStatus: number | null = null;
      try {
        const first = run();
        firstStatus = first.status;
        firstOut = `${first.stdout || ""}${first.stderr || ""}`;
        const second = run();
        secondStatus = second.status;
        secondOut = `${second.stdout || ""}${second.stderr || ""}`;
      } finally {
        try {
          makeWritable(copy);
          rmSync(tmp, { recursive: true, force: true });
        } catch {
          // temp cleanup is not the contract
        }
      }

      expect({
        firstStatus,
        secondStatus,
        secondDenied: /Permission denied/.test(secondOut),
        header: existsSync(SPX_HEADER),
        secondOut,
        firstOut,
      }).toEqual(
        expect.objectContaining({
          firstStatus: 0,
          secondStatus: 0,
          secondDenied: false,
          header: true,
        })
      );
    },
    180000
  );
});
