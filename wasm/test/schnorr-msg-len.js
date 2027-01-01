#!/usr/bin/env node
"use strict";

const path = require("path");
const { pathToFileURL } = require("url");
const {
  SECP256K1_BIP340_ROW0_MESSAGE,
  SECP256K1_BIP340_ROW0_SECRET,
} = require("../../tests/vectors/wasm/secp256k1_bip340_golden_vectors");

const EXACT_32 =
  "Message must be exactly 32 bytes for SECP256K1_SCHNORR (BIP-340 message hash)";

function fail(message) {
  console.error("FAIL:", message);
  process.exitCode = 1;
}

function expectThrow(fn, needle, label) {
  try {
    fn();
    fail(`${label}: expected throw`);
  } catch (err) {
    const text = err && err.message ? String(err.message) : String(err);
    if (!text.includes(needle)) {
      fail(`${label}: unexpected error: ${text}`);
      return;
    }
    console.log(`ok ${label}`);
  }
}

async function main() {
  const wrapperPath = path.join(__dirname, "../dist/index.mjs");
  const wasm = await import(pathToFileURL(wrapperPath).href);
  const { Algorithm, bitcoinpqc } = wasm;
  await bitcoinpqc.init();

  const algorithm = Algorithm.SECP256K1_SCHNORR;
  const message = new Uint8Array(SECP256K1_BIP340_ROW0_MESSAGE);
  const keys = bitcoinpqc.generateKeypair(algorithm, SECP256K1_BIP340_ROW0_SECRET);
  const dummySig = { bytes: new Uint8Array(64), size: 64 };

  const cases = [
    ["0-byte", new Uint8Array(0)],
    ["31-byte", new Uint8Array(message.subarray(0, 31))],
    ["33-byte", (() => {
      const longer = new Uint8Array(33);
      longer.set(message);
      return longer;
    })()],
    ["64-byte", (() => {
      const longer = new Uint8Array(64);
      longer.set(message);
      longer.fill(0x01, 32);
      return longer;
    })()],
  ];

  for (const [name, msg] of cases) {
    expectThrow(
      () => bitcoinpqc.sign(keys.secretKey, msg, algorithm),
      EXACT_32,
      `sign rejects ${name}`
    );
    expectThrow(
      () => bitcoinpqc.verify(keys.publicKey, msg, dummySig, algorithm),
      EXACT_32,
      `verify rejects ${name}`
    );
  }

  const signature = bitcoinpqc.sign(keys.secretKey, message, algorithm);
  if (!bitcoinpqc.verify(keys.publicKey, message, signature, algorithm)) {
    fail("32-byte sign/verify must succeed");
  } else {
    console.log("ok 32-byte sign and verify");
  }

  const prefix33 = new Uint8Array(33);
  prefix33.set(message);
  expectThrow(
    () => bitcoinpqc.verify(keys.publicKey, prefix33, signature, algorithm),
    EXACT_32,
    "prefix-collision 33-byte verify fails closed"
  );

  const prefix64 = new Uint8Array(64);
  prefix64.set(message);
  prefix64.fill(0x01, 32);
  expectThrow(
    () => bitcoinpqc.verify(keys.publicKey, prefix64, signature, algorithm),
    EXACT_32,
    "prefix-collision 64-byte verify fails closed"
  );

  expectThrow(
    () => bitcoinpqc.sign(keys.secretKey, new Uint16Array(16), algorithm),
    "Uint8Array",
    "sign rejects Uint16Array"
  );
  expectThrow(
    () => bitcoinpqc.sign(keys.secretKey, new Uint32Array(8), algorithm),
    "Uint8Array",
    "sign rejects Uint32Array"
  );
  expectThrow(
    () => bitcoinpqc.generateKeypair(99, SECP256K1_BIP340_ROW0_SECRET),
    "integer",
    "rejects non-member algorithm id"
  );

  const mod = bitcoinpqc.getModule();
  function cVerify(msg) {
    const publicKeyPtr = mod._malloc(keys.publicKey.length);
    const messagePtr = mod._malloc(msg.length || 1);
    const signaturePtr = mod._malloc(signature.bytes.length);
    try {
      mod.HEAPU8.set(keys.publicKey, publicKeyPtr);
      if (msg.length > 0) {
        mod.HEAPU8.set(msg, messagePtr);
      }
      mod.HEAPU8.set(signature.bytes, signaturePtr);
      return mod.ccall(
        "bitcoin_pqc_verify",
        "number",
        ["number", "number", "number", "number", "number", "number", "number"],
        [
          algorithm,
          publicKeyPtr,
          keys.publicKey.length,
          messagePtr,
          msg.length,
          signaturePtr,
          signature.bytes.length,
        ]
      );
    } finally {
      mod._free(publicKeyPtr);
      mod._free(messagePtr);
      mod._free(signaturePtr);
    }
  }

  for (const [name, msg] of cases) {
    const result = cVerify(msg);
    if (result === 0) {
      fail(`C verify of ${name} prefix must fail closed, got OK`);
    } else {
      console.log(`ok C verify rejects ${name} (code ${result})`);
    }
  }

  const ok32 = cVerify(message);
  if (ok32 !== 0) {
    fail(`C verify of exact 32-byte message must succeed, got ${ok32}`);
  } else {
    console.log("ok C verify accepts exact 32-byte message");
  }

  if (process.exitCode) {
    process.exit(process.exitCode);
  }
  console.log("schnorr-msg-len: all checks passed");
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
