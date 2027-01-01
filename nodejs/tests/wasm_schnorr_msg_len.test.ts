import path from "path";
import { pathToFileURL } from "url";

import type { BitcoinPQC } from "../wasm";

import {
  SECP256K1_BIP340_ROW0_MESSAGE,
  SECP256K1_BIP340_ROW0_SECRET,
} from "../../tests/vectors/nodejs/secp256k1_bip340_golden_vectors";

const EXACT_32 =
  "Message must be exactly 32 bytes for SECP256K1_SCHNORR (BIP-340 message hash)";

type WasmAlgorithm = {
  SECP256K1_SCHNORR: number;
};

type WasmWrapper = {
  Algorithm: WasmAlgorithm;
  bitcoinpqc: BitcoinPQC;
};

async function loadNodejsWasmWrapper(): Promise<WasmWrapper> {
  const filename = path.resolve(__dirname, "../wasm/index.mjs");
  const loaded = (await import(pathToFileURL(filename).href)) as WasmWrapper;
  return loaded;
}

function expectExact32(fn: () => unknown): void {
  expect(fn).toThrow(EXACT_32);
}

describe("WASM SECP256K1_SCHNORR exact 32-byte message", () => {
  let Algorithm: WasmAlgorithm;
  let bitcoinpqc: BitcoinPQC;
  const message = SECP256K1_BIP340_ROW0_MESSAGE;

  beforeAll(async () => {
    const loaded = await loadNodejsWasmWrapper();
    Algorithm = loaded.Algorithm;
    bitcoinpqc = loaded.bitcoinpqc;
    await bitcoinpqc.init();
  });

  function algorithm(): number {
    return Algorithm.SECP256K1_SCHNORR;
  }

  function keypair() {
    return bitcoinpqc.generateKeypair(algorithm(), SECP256K1_BIP340_ROW0_SECRET);
  }

  test("sign and verify reject 0-byte Buffer and Uint8Array messages", () => {
    const keys = keypair();
    const asBuffer = Buffer.alloc(0);
    const asUint8 = new Uint8Array(0);
    const dummySig = { bytes: new Uint8Array(64), size: 64 };

    expect(asBuffer.length).toBe(0);
    expect(asUint8.length).toBe(0);

    expectExact32(() => bitcoinpqc.sign(keys.secretKey, asBuffer, algorithm()));
    expectExact32(() => bitcoinpqc.sign(keys.secretKey, asUint8, algorithm()));
    expectExact32(() =>
      bitcoinpqc.verify(keys.publicKey, asBuffer, dummySig, algorithm())
    );
    expectExact32(() =>
      bitcoinpqc.verify(keys.publicKey, asUint8, dummySig, algorithm())
    );
  });

  test("sign and verify reject 31-byte Buffer and Uint8Array messages", () => {
    const keys = keypair();
    const asBuffer = Buffer.from(message.subarray(0, 31));
    const asUint8 = new Uint8Array(31);
    asUint8.set(message.subarray(0, 31));
    const dummySig = { bytes: new Uint8Array(64), size: 64 };

    expect(asBuffer.length).toBe(31);
    expect(asUint8.length).toBe(31);

    expectExact32(() => bitcoinpqc.sign(keys.secretKey, asBuffer, algorithm()));
    expectExact32(() => bitcoinpqc.sign(keys.secretKey, asUint8, algorithm()));
    expectExact32(() =>
      bitcoinpqc.verify(keys.publicKey, asBuffer, dummySig, algorithm())
    );
    expectExact32(() =>
      bitcoinpqc.verify(keys.publicKey, asUint8, dummySig, algorithm())
    );
  });

  test("sign and verify reject 33-byte Buffer and Uint8Array messages", () => {
    const keys = keypair();
    const asBuffer = Buffer.concat([message, Buffer.from([0x00])]);
    const asUint8 = new Uint8Array(33);
    asUint8.set(message);
    asUint8[32] = 0x00;
    const dummySig = { bytes: new Uint8Array(64), size: 64 };

    expect(asBuffer.length).toBe(33);
    expect(asUint8.length).toBe(33);

    expectExact32(() => bitcoinpqc.sign(keys.secretKey, asBuffer, algorithm()));
    expectExact32(() => bitcoinpqc.sign(keys.secretKey, asUint8, algorithm()));
    expectExact32(() =>
      bitcoinpqc.verify(keys.publicKey, asBuffer, dummySig, algorithm())
    );
    expectExact32(() =>
      bitcoinpqc.verify(keys.publicKey, asUint8, dummySig, algorithm())
    );
  });

  test("sign and verify reject 64-byte Buffer and Uint8Array messages", () => {
    const keys = keypair();
    const asBuffer = Buffer.concat([message, Buffer.alloc(32, 0x01)]);
    const asUint8 = new Uint8Array(64);
    asUint8.set(message);
    asUint8.fill(0x01, 32);
    const dummySig = { bytes: new Uint8Array(64), size: 64 };

    expect(asBuffer.length).toBe(64);
    expect(asUint8.length).toBe(64);

    expectExact32(() => bitcoinpqc.sign(keys.secretKey, asBuffer, algorithm()));
    expectExact32(() => bitcoinpqc.sign(keys.secretKey, asUint8, algorithm()));
    expectExact32(() =>
      bitcoinpqc.verify(keys.publicKey, asBuffer, dummySig, algorithm())
    );
    expectExact32(() =>
      bitcoinpqc.verify(keys.publicKey, asUint8, dummySig, algorithm())
    );
  });

  test("valid 32-byte signature fails verify against 33-byte prefix concat", () => {
    const keys = keypair();
    const signature = bitcoinpqc.sign(keys.secretKey, message, algorithm());
    const longer = Buffer.concat([message, Buffer.from([0x00])]);

    expect(longer.length).toBe(33);
    expectExact32(() =>
      bitcoinpqc.verify(keys.publicKey, longer, signature, algorithm())
    );
  });

  test("valid 32-byte signature fails verify against 64-byte prefix-sharing buffer", () => {
    const keys = keypair();
    const signature = bitcoinpqc.sign(keys.secretKey, message, algorithm());
    const longer = Buffer.concat([message, Buffer.alloc(32, 0x01)]);

    expect(longer.length).toBe(64);
    expectExact32(() =>
      bitcoinpqc.verify(keys.publicKey, longer, signature, algorithm())
    );
  });

  test("32-byte sign and verify still work", () => {
    const keys = keypair();
    expect(message.length).toBe(32);

    const signature = bitcoinpqc.sign(keys.secretKey, message, algorithm());
    expect(signature.bytes.length).toBe(bitcoinpqc.signatureSize(algorithm()));
    expect(
      bitcoinpqc.verify(keys.publicKey, message, signature, algorithm())
    ).toBe(true);
  });

  test("sign and verify reject Uint16Array and Uint32Array inputs", () => {
    const keys = keypair();
    const asUint16 = new Uint16Array(16);
    const asUint32 = new Uint32Array(8);
    const dummySig = { bytes: new Uint8Array(64), size: 64 };

    expect(() =>
      bitcoinpqc.sign(keys.secretKey, asUint16 as unknown as Uint8Array, algorithm())
    ).toThrow(/Uint8Array/);
    expect(() =>
      bitcoinpqc.sign(keys.secretKey, asUint32 as unknown as Uint8Array, algorithm())
    ).toThrow(/Uint8Array/);
    expect(() =>
      bitcoinpqc.verify(
        keys.publicKey,
        asUint16 as unknown as Uint8Array,
        dummySig,
        algorithm()
      )
    ).toThrow(/Uint8Array/);
    expect(() =>
      bitcoinpqc.verify(
        keys.publicKey,
        asUint32 as unknown as Uint8Array,
        dummySig,
        algorithm()
      )
    ).toThrow(/Uint8Array/);
  });
});
