{
  description = "libbitcoinpqc-bindings: Rust/Python/Node/WASM bindings for libbitcoinpqc";

  inputs = {
    # Published C library commit from the Operator.
    libbitcoinpqc.url = "github:cryptoquick/libbitcoinpqc/b092a8cc9412f4c542d814f01ef7d637705e2aac";

    # Nightly toolchain for cargo-fuzz (requires -Zsanitizer=address).
    fenix = {
      url = "github:nix-community/fenix";
      inputs.nixpkgs.follows = "libbitcoinpqc/nixpkgs";
    };

    # rustc 1.100.1 matching rust-toolchain.toml.
    # Overlay rev is oxalica HEAD 2026-12-04; still ships
    # manifests/stable/1.100.1.nix.
    rust-overlay = {
      url = "github:oxalica/rust-overlay/1928353e39033deab9c4e158c48ece41258878ce";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # Node sync copies SECP256K1_SRC (nodejs/scripts/sync-c-sources.sh).
    # Master commit, not the branch name and not the v0.7.1 tag.
    # Hash: /tmp/libbitcoinpqc-secp-pin.txt
    secp256k1-nodejs = {
      url = "git+https://github.com/bitcoin-core/secp256k1?rev=48305687ffb17d1785f213113487ab2c8aeb37d8";
      flake = false;
    };

    # wasm/vendor/secp256k1 is gitignored. cargo wasm checks copy this v0.7.1
    # snapshot (build.rs SECP256K1_COMMIT). Not secp256k1-nodejs 48305687.
    # GitHub fetch so CI does not need a laptop path.
    secp256k1-wasm = {
      url = "git+https://github.com/bitcoin-core/secp256k1?rev=1a53f4961f337b4d166c25fce72ef0dc88806618";
      flake = false;
    };

    # Share the upstream toolchain pins.
    nixpkgs.follows = "libbitcoinpqc/nixpkgs";
    flake-parts.follows = "libbitcoinpqc/flake-parts";
    systems.follows = "libbitcoinpqc/systems";
  };

  outputs = inputs @ {
    self,
    libbitcoinpqc,
    fenix,
    rust-overlay,
    secp256k1-nodejs,
    secp256k1-wasm,
    nixpkgs,
    flake-parts,
    systems,
    ...
  }:
    flake-parts.lib.mkFlake {inherit inputs;} {
      systems = import systems;

      perSystem = {
        config,
        pkgs,
        system,
        ...
      }: let
        inherit (pkgs) lib;

        pkgsRust = import nixpkgs {
          inherit system;
          overlays = [rust-overlay.overlays.default];
        };
        # rust-toolchain.toml is gitignored; pin 1.100.1 here so eval does not
        # depend on that untracked file.
        rustToolchain = pkgsRust.rust-bin.stable."1.100.1".default.override {
          extensions = ["rust-src" "clippy" "rustfmt"];
          targets = ["wasm32-unknown-unknown"];
        };
        rustPlatform = pkgsRust.makeRustPlatform {
          cargo = rustToolchain;
          rustc = rustToolchain;
        };

        libbitcoinpqcDrv = libbitcoinpqc.packages.${system}.libbitcoinpqc;
        upstreamChecks = libbitcoinpqc.checks.${system};

        # Full C tree for Node sync. Path input, not builtins.path on the parent
        # (a submodule gitlink may be absent from that copy).
        libbitcoinpqcSrc = libbitcoinpqc.outPath;

        nightlyToolchain = fenix.packages.${system}.latest.withComponents [
          "cargo"
          "rustc"
          "rust-src"
          "llvm-tools"
        ];

        fuzzTargets = [
          "keypair_generation"
          "sign_verify"
          "cross_algorithm"
          "key_parsing"
          "signature_parsing"
        ];

        # wasm/vendor/secp256k1 is gitignored, so the flake git source omits it.
        # This is the v0.7.1 snapshot (not secp256k1-nodejs 48305687). GitHub
        # fetch so CI does not need a laptop path.
        secp256k1WasmVendor = secp256k1-wasm;
        # Place the snapshot where build.rs looks. No git, no network clone.
        installWasmSecp = ''
          rm -rf wasm/vendor/secp256k1
          mkdir -p wasm/vendor/secp256k1
          cp -a ${secp256k1WasmVendor}/. wasm/vendor/secp256k1/
          chmod -R u+w wasm/vendor/secp256k1
        '';
        # The parent git tree records libbitcoinpqc as a gitlink, so the
        # unpacked libbitcoinpqc/ directory is empty. Wasm compiles the C
        # sources the published pin ships, including src/secp256k1_schnorr.c.
        # Same copy emscripten-test and nodejs-test already do.
        installLibbitcoinpqcSrc = ''
          rm -rf libbitcoinpqc
          mkdir -p libbitcoinpqc
          cp -a ${libbitcoinpqcSrc}/. libbitcoinpqc/
          chmod -R u+w libbitcoinpqc
        '';

        # builtins.path (not cleanSource) so checked-out submodule files are visible
        # to Nix even though git ls-files only records the gitlink.
        src = builtins.path {
          path = ./.;
          name = "libbitcoinpqc-bindings";
          filter = path: type: let
            base = baseNameOf path;
          in
            !(base == "build" && type == "directory")
            && !(base == "target" && type == "directory")
            && !(base == "result" || lib.hasPrefix "result-" base)
            && !(base == "node_modules" && type == "directory")
            && !(base == ".git" && type == "directory");
        };

        rustEnv = {
          LIBBITCOINPQC_PREFIX = libbitcoinpqcDrv;
          LIBCLANG_PATH = "${pkgs.libclang.lib}/lib";
          BINDGEN_EXTRA_CLANG_ARGS = "-I${libbitcoinpqcDrv}/include";
        };

        rustNativeBuildInputs = with pkgs; [
          pkg-config
          clang
          libclang
          libbitcoinpqcDrv
        ];

        rustCommon = {
          inherit src;
          pname = "bitcoinpqc";
          version = "0.5.0";
          cargoLock = {
            lockFile = ./Cargo.lock;
            outputHashes = {};
          };
          nativeBuildInputs = rustNativeBuildInputs;
          buildInputs = [libbitcoinpqcDrv];
          env = rustEnv;
        };

        bitcoinpqc = rustPlatform.buildRustPackage (rustCommon
          // {
            # libbitcoinpqc is not thread-safe under parallel integration tests.
            checkPhase = ''
              runHook preCheck
              cargo test --offline -- --test-threads=1
              cargo test --offline --features serde -- --test-threads=1
              runHook postCheck
            '';
            meta = with lib; {
              description = "Tapscript signature algorithms for Bitcoin P2MR (BIP 360)";
              homepage = "https://github.com/cryptoquick/libbitcoinpqc-bindings";
              license = licenses.mit;
              platforms = platforms.unix;
            };
          });

        rust-fmt =
          pkgs.runCommand "bitcoinpqc-rust-fmt" {
            nativeBuildInputs = [rustToolchain];
            inherit src;
          } ''
            set -euo pipefail
            cd "$src"
            cargo fmt --all -- --check
            mkdir -p $out
            echo ok > $out/result
          '';

        rust-clippy = rustPlatform.buildRustPackage (rustCommon
          // {
            pname = "bitcoinpqc-clippy";
            nativeBuildInputs = rustNativeBuildInputs ++ [rustToolchain];
            doCheck = true;
            checkPhase = ''
              runHook preCheck
              cargo clippy --offline -- -D warnings
              runHook postCheck
            '';
          });

        # Workspace member (`Cargo.toml`); shares root lock/vendor.
        fuzzBuildCommon =
          rustCommon
          // {
            pname = "libbitcoinpqc-fuzz";
            version = "0.0.0";
            buildAndTestSubPackages = false;
            cargoBuildFlags = ["-p" "libbitcoinpqc-fuzz"];
          };

        fuzz-compile = rustPlatform.buildRustPackage (fuzzBuildCommon
          // {
            doCheck = false;
            # Match CI `cd fuzz && cargo check` (no libFuzzer link on stable).
            buildPhase = ''
              runHook preBuild
              cargo check --offline -p libbitcoinpqc-fuzz
              runHook postBuild
            '';
            installPhase = ''
              runHook preInstall
              mkdir -p "$out"
              echo ok > "$out/result"
              runHook postInstall
            '';
          });

        # Nightly libFuzzer smoke (offline via root vendor; no cargo-fuzz network in sandbox).
        fuzzRustPlatform = pkgs.makeRustPlatform {
          cargo = nightlyToolchain;
          rustc = nightlyToolchain;
        };

        fuzz-smoke = fuzzRustPlatform.buildRustPackage (fuzzBuildCommon
          // {
            pname = "bitcoinpqc-fuzz-smoke";
            cargoBuildFlags = ["-p" "libbitcoinpqc-fuzz" "--bins"];
            nativeBuildInputs =
              rustNativeBuildInputs
              ++ [
                pkgs.llvmPackages.llvm
              ];
            buildInputs = [libbitcoinpqcDrv pkgs.stdenv.cc.cc.lib];
            env =
              rustEnv
              // {
                ASAN_OPTIONS = "detect_odr_violation=0";
                RUSTFLAGS =
                  "-Zsanitizer=address -Cdebug-assertions -Ccodegen-units=1"
                  + " -C link-arg=-L${libbitcoinpqcDrv}/lib"
                  + " -C link-arg=-lbitcoinpqc"
                  + " -C link-arg=-lsecp256k1"
                  + " -C link-arg=-lpthread"
                  + " -C link-arg=-lm";
              };
            doCheck = true;
            checkPhase = ''
              runHook preCheck
              export LD_LIBRARY_PATH="${lib.makeLibraryPath [pkgs.stdenv.cc.cc.lib libbitcoinpqcDrv]}"
              host_triple="$(rustc -vV | awk '/^host:/ { print $2 }')"
              bin_dir="target/''${host_triple}/release"
              for target in ${lib.concatStringsSep " " fuzzTargets}; do
                echo "=== fuzz smoke: $target ==="
                mkdir -p "fuzz/corpus/$target"
                "$bin_dir/$target" -max_total_time=2 "fuzz/corpus/$target"
              done
              runHook postCheck
            '';
          });

        # Fast benchmark smoke: `sizes` group only (no CI=true; criterion needs sample_size >= 10).
        bench-smoke = rustPlatform.buildRustPackage (rustCommon
          // {
            pname = "bitcoinpqc-bench-smoke";
            doCheck = true;
            checkPhase = ''
              runHook preCheck
              cargo bench --features bench --bench sig_benchmarks -- sizes
              runHook postCheck
            '';
          });

        vectors-in-sync =
          pkgs.runCommand "bitcoinpqc-vectors-in-sync" {
            nativeBuildInputs = [pkgs.python3 pkgs.diffutils];
            inherit src;
          } ''
            set -euo pipefail
            work=$(mktemp -d)
            cp -r "$src/." "$work/"
            chmod -R u+w "$work"
            cd "$work"
            bindings_paths=(
              tests/vectors/fixtures
              tests/vectors/rust
              tests/vectors/python
              tests/vectors/nodejs
              tests/vectors/wasm
            )
            snapshot() {
              find "''${bindings_paths[@]}" -type f 2>/dev/null | LC_ALL=C sort | while read -r path; do
                echo "==$path=="
                cat "$path"
              done
            }
            before=$(mktemp)
            after=$(mktemp)
            snapshot > "$before"
            python3 scripts/sync-golden-vectors.py
            snapshot > "$after"
            if ! cmp -s "$before" "$after"; then
              echo "golden vectors out of sync with tests/vectors/fixtures/ (run: make sync-vectors)" >&2
              diff -u "$before" "$after" >&2 || true
              exit 1
            fi
            mkdir -p $out
            echo ok > $out/result
          '';

        no-skipped-tests =
          pkgs.runCommand "bitcoinpqc-no-skipped-tests" {
            nativeBuildInputs = [pkgs.ripgrep];
            inherit src;
          } ''
            set -euo pipefail
            cd "$src"
            set +e
            rg '#\[ignore|it\.skip|describe\.skip|test\.skip|@unittest\.skip|@pytest\.mark\.skip' \
              tests/ python/tests nodejs/tests wasm/test
            code=$?
            set -e
            case "$code" in
              0)
                echo "skipped/ignored tests found in E2E trees" >&2
                exit 1
                ;;
              1) ;;
              *)
                echo "ripgrep failed with exit code $code" >&2
                exit "$code"
                ;;
            esac
            mkdir -p $out
            echo ok > $out/result
          '';

        python-test =
          pkgs.runCommand "bitcoinpqc-python-test" {
            nativeBuildInputs = [pkgs.python3];
            inherit src;
          } ''
            set -euo pipefail
            work=$(mktemp -d)
            cp -r "$src/." "$work/"
            chmod -R u+w "$work"
            libdir="${libbitcoinpqcDrv}/lib"
            export LD_LIBRARY_PATH="$libdir''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
            # Darwin _find_library reads DYLD_LIBRARY_PATH; the sandbox may strip it.
            export DYLD_LIBRARY_PATH="$libdir''${DYLD_LIBRARY_PATH:+:$DYLD_LIBRARY_PATH}"
            # cwd is the first _find_library path. Copy the platform soname if present.
            for name in libbitcoinpqc.dylib libbitcoinpqc.so; do
              if [ -e "$libdir/$name" ]; then
                cp "$libdir/$name" "$work/python/"
              fi
            done
            cd "$work/python"
            python3 -m unittest discover -s tests -v
            mkdir -p $out
            echo ok > $out/result
          '';

        nodejs-test = pkgs.buildNpmPackage {
          pname = "bitcoinpqc-nodejs-test";
          version = "0.5.0";
          src = src;
          # Keep the full tree so `scripts/sync-c-sources.sh` can read ../libbitcoinpqc.
          npmRoot = "nodejs";
          npmDepsHash = "sha256-BeZEC3TLcBweF+otE+JfVLkrUKtKS253eAAhacFoUGM=";
          nodejs = pkgs.nodejs_22;

          nativeBuildInputs = with pkgs; [
            bash
            python3
            node-gyp
            pkg-config
          ];

          # package.json install/prepare hooks run node-gyp before C sources are synced.
          npmFlags = ["--ignore-scripts"];

          buildPhase = ''
            runHook preBuild
            rm -rf libbitcoinpqc
            cp -r ${libbitcoinpqcSrc} libbitcoinpqc
            chmod -R u+w libbitcoinpqc
            cd nodejs
            export SECP256K1_SRC="${secp256k1-nodejs}"
            bash scripts/sync-c-sources.sh
            chmod -R u+w src/c_sources
            ./node_modules/.bin/tsc -p .
            node-gyp rebuild
            runHook postBuild
          '';

          doCheck = true;
          checkPhase = ''
            runHook preCheck
            npm test
            runHook postCheck
          '';

          installPhase = ''
            mkdir -p $out
            echo ok > $out/result
          '';
        };

        # Unwrapped clang: the cc-wrapper injects host glibc headers, which
        # break --target=wasm32-unknown-unknown (gnu/stubs-32.h).
        wasm32Clang = pkgs.writeShellScript "bitcoinpqc-wasm32-clang" ''
          exec ${pkgs.clang.cc}/bin/clang -include ${./wasm/secp_memmove_fix.h} "$@"
        '';

        wasmBuildEnv = {
          "CC_wasm32-unknown-unknown" = wasm32Clang;
        };

        wasm-check = rustPlatform.buildRustPackage (rustCommon
          // {
            pname = "bitcoinpqc-wasm-check";
            env = rustEnv // wasmBuildEnv;
            hardeningDisable = ["zerocallusedregs"];
            doCheck = true;
            preCheck = ''
              ${installLibbitcoinpqcSrc}
              ${installWasmSecp}
            '';
            checkPhase = ''
              runHook preCheck
              cargo check --target wasm32-unknown-unknown
              runHook postCheck
            '';
          });

        wasm-pack-test = rustPlatform.buildRustPackage (rustCommon
          // {
            pname = "bitcoinpqc-wasm-pack-test";
            env = rustEnv // wasmBuildEnv;
            hardeningDisable = ["zerocallusedregs"];
            # Nixpkgs rustc substitutes linker "lld" for bundled "rust-lld".
            # wasm-pack runs `cargo install wasm-bindgen-cli --version 0.2.127`
            # unless `wasm-bindgen --version` on PATH already equals that.
            # pkgs.wasm-bindgen-cli is 0.2.130, which does not match.
            nativeBuildInputs =
              rustNativeBuildInputs
              ++ [
                pkgs.wasm-pack
                pkgs.nodejs_22
                pkgs.lld
                pkgs.wasm-bindgen-cli_0_2_127
              ];
            doCheck = true;
            preCheck = ''
              ${installLibbitcoinpqcSrc}
              ${installWasmSecp}
            '';
            checkPhase = ''
              runHook preCheck
              export HOME="$TMPDIR/home"
              mkdir -p "$HOME"
              wasm-pack test --node
              runHook postCheck
            '';
          });

        # Every lockfile tarball. hash is that entry's integrity string.
        emscriptenNpmLock = lib.importJSON ./wasm/package-lock.json;
        emscriptenNpmEntries = lib.mapAttrsToList (
          _: module: {
            resolved = module.resolved;
            src = pkgs.fetchurl {
              url = module.resolved;
              hash =
                if module ? integrity
                then module.integrity
                else throw "wasm/package-lock.json entry has resolved but no integrity";
            };
          }
        ) (lib.filterAttrs (_: module: module ? resolved) emscriptenNpmLock.packages);
        emscriptenNpmMap = pkgs.writeText "emscripten-npm-resolved.json" ''
          {
          ${lib.concatMapStringsSep ",\n" (entry: ''"${entry.resolved}": "${entry.src}"'') emscriptenNpmEntries}
          }
        '';
        # Point npm ci at those store paths. package.json versions stay as locked.
        emscriptenNpmRewrite = pkgs.writeText "rewrite-emscripten-lock.js" ''
          const fs = require("fs");
          const map = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
          const lockPath = process.argv[3];
          const lock = JSON.parse(fs.readFileSync(lockPath, "utf8"));
          const walk = (value) => {
            if (!value || typeof value !== "object") return;
            if (
              typeof value.resolved === "string"
              && Object.prototype.hasOwnProperty.call(map, value.resolved)
            ) {
              value.resolved = "file:" + map[value.resolved];
            }
            for (const key of Object.keys(value)) walk(value[key]);
          };
          walk(lock);
          fs.writeFileSync(lockPath, JSON.stringify(lock) + "\n");
        '';

        # Same commands as `just emscripten`: npm ci, npm run build, npm test.
        # secp256k1-nodejs is rev 48305687. wasm_build.sh skips the clone when
        # src/secp256k1.c and the two precomputed sources are present.
        emscripten-test =
          pkgs.runCommand "bitcoinpqc-emscripten-test" {
            nativeBuildInputs = [
              pkgs.emscripten
              pkgs.nodejs_22
              pkgs.python3
            ];
            inherit src;
          } ''
            set -euo pipefail
            work=$(mktemp -d)
            cp -a "$src/." "$work/"
            chmod -R u+w "$work"
            rm -rf "$work/libbitcoinpqc"
            mkdir -p "$work/libbitcoinpqc"
            cp -a ${libbitcoinpqcSrc}/. "$work/libbitcoinpqc/"
            chmod -R u+w "$work/libbitcoinpqc"
            secp_dest="$work/wasm/vendor/secp256k1"
            rm -rf "$secp_dest"
            mkdir -p "$secp_dest"
            cp -a ${secp256k1-nodejs}/. "$secp_dest/"
            chmod -R u+w "$secp_dest"
            sed -i "1s|.*|#!${pkgs.bash}/bin/bash|" "$work/wasm/bin/wasm_build.sh"
            export HOME="$work/home"
            mkdir -p "$HOME"
            export npm_config_cache="$work/npm-cache"
            cd "$work/wasm"
            node ${emscriptenNpmRewrite} ${emscriptenNpmMap} package-lock.json
            npm config set offline true
            npm ci
            # tsc is "#!/usr/bin/env node". The sandbox has no /usr/bin/env.
            # node_modules/.bin/tsc is a symlink to this file, same rewrite as wasm_build.sh.
            sed -i "1s|.*|#!${pkgs.nodejs_22}/bin/node|" node_modules/typescript/bin/tsc
            npm run build
            npm test
            mkdir -p $out
            echo ok > $out/result
          '';

        fmt-check =
          pkgs.runCommand "bitcoinpqc-bindings-fmt" {
            nativeBuildInputs = [pkgs.alejandra];
          } ''
            set -euo pipefail
            alejandra --check ${src}/flake.nix
            mkdir -p $out
            echo ok > $out/result
          '';

        # The C library input is the published GitHub revision.
        input-pin-sync =
          pkgs.runCommand "bitcoinpqc-input-pin-sync" {
            nativeBuildInputs = [pkgs.gnugrep];
            inherit src;
          } ''
            set -euo pipefail
            inputs_section=$(sed -n '1,/^  outputs =/p' "$src/flake.nix")
            printf '%s\n' "$inputs_section" | grep -F -q 'libbitcoinpqc.url = "github:cryptoquick/libbitcoinpqc/b092a8cc9412f4c542d814f01ef7d637705e2aac";'
            if grep -F -q "builtins.fetch""Tree" "$src/flake.nix"; then
              echo "libbitcoinpqc source must be the github rev, not fetchTree" >&2
              exit 1
            fi
            stale_rev="053e9545""34b13c1dbdc8ef4f9ae4d93bb301bab6"
            if grep -F -q "$stale_rev" "$src/flake.nix"; then
              echo "stale libbitcoinpqc rev 053e954 is still required" >&2
              exit 1
            fi
            mkdir -p $out
            echo ok > $out/result
          '';
      in {
        packages = {
          default = bitcoinpqc;
          inherit bitcoinpqc;
          libbitcoinpqc = libbitcoinpqcDrv;
          inherit wasm-check wasm-pack-test;
          emscripten = emscripten-test;
        };

        checks = {
          # Upstream C library gate (ctest, naming, install smoke, secp pin).
          inherit (upstreamChecks) libbitcoinpqc fmt naming install-smoke pin-sync;

          # Rust crate.
          rust = bitcoinpqc;
          rust-fmt = rust-fmt;
          rust-clippy = rust-clippy;

          # Fuzz (stable compile + nightly libFuzzer smoke).
          fuzz-compile = fuzz-compile;
          fuzz = fuzz-smoke;

          # Benchmark smoke (informational; full suite: `cargo bench --features bench`).
          bench = bench-smoke;

          # Bindings policy gates.
          bindings-fmt = fmt-check;
          input-pin-sync = input-pin-sync;
          vectors-in-sync = vectors-in-sync;
          no-skipped-tests = no-skipped-tests;

          # Language bindings.
          python = python-test;
          nodejs = nodejs-test;

          # Wasm cargo check, wasm-pack, and the Emscripten package tests.
          inherit wasm-check wasm-pack-test;
          emscripten = emscripten-test;
        };

        devShells.default = pkgs.mkShell {
          inputsFrom = [libbitcoinpqcDrv bitcoinpqc];
          packages = with pkgs; [
            rustToolchain
            rust-analyzer
            nightlyToolchain
            cargo-fuzz
            wasm-pack
            just
            alejandra
            ripgrep
            python3
            nodejs_22
          ];
          env = rustEnv;
          shellHook = ''
            echo "libbitcoinpqc-bindings dev shell (hermetic C lib from flake)"
            echo "  libbitcoinpqc: ${libbitcoinpqcDrv}"
            echo ""
            echo "Gate:     nix flake check -L"
            echo "Rust:     cargo test -- --test-threads=1"
            echo "Fuzz:     cargo +nightly fuzz run <target> -- -max_total_time=2"
            echo "Bench:    cargo bench --features bench --bench sig_benchmarks -- sizes"
            echo "Host:     just test"
          '';
        };

        formatter = pkgs.alejandra;
      };
    };
}
