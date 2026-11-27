#!/usr/bin/env node
"use strict";

const pkg = require("../package.json");

if (pkg.name !== "bitcoinpqc") {
  console.error(`wasm package name ${pkg.name}`);
  process.exit(1);
}
if (pkg.version !== "0.5.0") {
  console.error(`wasm package version ${pkg.version}`);
  process.exit(1);
}
if (pkg.private !== true) {
  console.error("emscripten package must stay private");
  process.exit(1);
}
console.log(`wasm bitcoinpqc ${pkg.version}`);
