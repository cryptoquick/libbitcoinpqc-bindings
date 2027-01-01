import { spawnSync } from "child_process";
import path from "path";

const NODEJS_ROOT = path.join(__dirname, "..");

describe("native addon absent", () => {
  test("getLibrary throws instead of using mock crypto", () => {
    const script = `
      const path = require("path");
      const Module = require("module");
      const origLoad = Module._load;
      Module._load = function (request, parent, isMain) {
        const id = String(request).replace(/\\\\/g, "/");
        if (id.includes("build/Release/bitcoinpqc")) {
          const err = new Error("Cannot find module '" + request + "'");
          err.code = "MODULE_NOT_FOUND";
          throw err;
        }
        return origLoad.apply(this, arguments);
      };
      require("ts-node").register({
        transpileOnly: true,
        compilerOptions: {
          module: "node16",
          moduleResolution: "node16",
          esModuleInterop: true,
          isolatedModules: true,
        },
      });
      try {
        const lib = require(path.join(${JSON.stringify(NODEJS_ROOT)}, "src", "library.ts"));
        if (typeof lib.setLibraryForTesting === "function") {
          process.stderr.write("HOOK_STILL_PRESENT\\n");
          process.exit(3);
        }
        lib.getLibrary();
        process.stderr.write("FALLBACK_DID_NOT_THROW\\n");
        process.exit(2);
      } catch (e) {
        const msg = e instanceof Error ? e.stack || e.message : String(e);
        process.stdout.write(msg + "\\n");
        if (/native bitcoinpqc addon/i.test(msg)) {
          process.exit(0);
        }
        process.stderr.write("THREW_UNEXPECTED\\n");
        process.exit(1);
      }
    `;

    const result = spawnSync(process.execPath, ["-e", script], {
      cwd: NODEJS_ROOT,
      encoding: "utf8",
      env: {
        ...process.env,
        NODE_PATH: path.join(NODEJS_ROOT, "node_modules"),
      },
    });

    const output = `${result.stdout || ""}${result.stderr || ""}`;
    expect(output).not.toMatch(/FALLBACK_DID_NOT_THROW/);
    expect(output).not.toMatch(/HOOK_STILL_PRESENT/);
    expect(output).not.toMatch(/THREW_UNEXPECTED/);
    expect({ status: result.status, output }).toEqual(
      expect.objectContaining({ status: 0 })
    );
    expect(output).toMatch(/native bitcoinpqc addon/i);
  });
});
