# Publishing WASM as part of npm `bitcoinpqc` 0.5.0

WASM is not a separate scoped package. The shipping npm identity is unscoped
[`bitcoinpqc`](https://www.npmjs.com/package/bitcoinpqc) **0.5.0**, with the
Emscripten build as the `bitcoinpqc/wasm` export. Do not publish
`@jbride/bitcoinpqc-wasm`. Do not add a GitHub publish job.

## Prerequisites

1. **Emscripten SDK** installed and activated (required to build WASM)
2. **Node.js** 14+ installed
3. **npm** account with publish rights on unscoped `bitcoinpqc`

## Build Steps

1. **Install dependencies:**
   ```bash
   cd wasm
   npm install
   ```

2. **Build the package:**
   ```bash
   npm run build
   ```

   This will:
   - Compile C sources to WebAssembly (`build:wasm`)
   - Compile TypeScript to JavaScript (`build:ts`)

3. **Test the build:**
   ```bash
   npm test
   ```

4. **Verify what will be packed:**
   ```bash
   npm pack --dry-run
   ```

## Publishing

Manual publish only. Use the repo publish script from the bindings root
(`scripts/publish-packages.sh`) so Node and WASM ship as one unscoped
`bitcoinpqc` 0.5.0. Do not `npm publish` this `wasm/` tree as
`@jbride/bitcoinpqc-wasm`.

The `prepublishOnly` script in this tree still builds WASM, TypeScript, and
`dist/` when a pack step runs.

## Package Structure

The published unscoped package includes WASM under the `./wasm` export:

```
bitcoinpqc@0.5.0
├── dist/                  # native Node API (from nodejs/)
└── wasm/                  # Emscripten build (from wasm/dist/)
    ├── index.js
    ├── index.d.ts
    ├── bitcoinpqc.js
    └── bitcoinpqc.wasm
```

## Versioning

Shipping version is **0.5.0** in `wasm/package.json`. Do not invent a bump
here.

## Installation for Users

```bash
npm install bitcoinpqc
```

Import the WASM entry as `bitcoinpqc/wasm`.

## Notes

- The WASM files (`bitcoinpqc.js` and `bitcoinpqc.wasm`) must be included in
  the published package
- Users do not need Emscripten to use the published package, only to build
  from source
