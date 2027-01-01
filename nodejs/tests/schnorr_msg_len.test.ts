import {
  Algorithm,
  ErrorCode,
  PqcError,
  generateKeyPair,
  sign,
  signatureSize,
  verify,
} from "../src";

import {
  SECP256K1_BIP340_ROW0_MESSAGE,
  SECP256K1_BIP340_ROW0_SECRET,
} from "../../tests/vectors/nodejs/secp256k1_bip340_golden_vectors";

function expectBadArgument(fn: () => unknown): void {
  try {
    fn();
    throw new Error("expected PqcError BAD_ARGUMENT");
  } catch (err) {
    expect(err).toBeInstanceOf(PqcError);
    expect((err as PqcError).code).toBe(ErrorCode.BAD_ARGUMENT);
  }
}

describe("SECP256K1_SCHNORR exact 32-byte message", () => {
  const algorithm = Algorithm.SECP256K1_SCHNORR;
  const message = SECP256K1_BIP340_ROW0_MESSAGE;

  function keypair() {
    return generateKeyPair(algorithm, SECP256K1_BIP340_ROW0_SECRET);
  }

  test("sign and verify reject 0-byte Buffer and Uint8Array messages", () => {
    const keys = keypair();
    const asBuffer = Buffer.alloc(0);
    const asUint8 = new Uint8Array(0);

    expect(asBuffer.length).toBe(0);
    expect(asUint8.length).toBe(0);

    expectBadArgument(() => sign(keys.secretKey, asBuffer));
    expectBadArgument(() => sign(keys.secretKey, asUint8));
    expectBadArgument(() =>
      verify(keys.publicKey, asBuffer, Buffer.alloc(64))
    );
    expectBadArgument(() =>
      verify(keys.publicKey, asUint8, Buffer.alloc(64))
    );
  });

  test("sign and verify reject 31-byte Buffer and Uint8Array messages", () => {
    const keys = keypair();
    const asBuffer = Buffer.from(message.subarray(0, 31));
    const asUint8 = new Uint8Array(31);
    asUint8.set(message.subarray(0, 31));

    expect(asBuffer.length).toBe(31);
    expect(asUint8.length).toBe(31);

    expectBadArgument(() => sign(keys.secretKey, asBuffer));
    expectBadArgument(() => sign(keys.secretKey, asUint8));
    expectBadArgument(() =>
      verify(keys.publicKey, asBuffer, Buffer.alloc(64))
    );
    expectBadArgument(() =>
      verify(keys.publicKey, asUint8, Buffer.alloc(64))
    );
  });

  test("sign and verify reject 33-byte Buffer and Uint8Array messages", () => {
    const keys = keypair();
    const asBuffer = Buffer.concat([message, Buffer.from([0x00])]);
    const asUint8 = new Uint8Array(33);
    asUint8.set(message);
    asUint8[32] = 0x00;

    expect(asBuffer.length).toBe(33);
    expect(asUint8.length).toBe(33);

    expectBadArgument(() => sign(keys.secretKey, asBuffer));
    expectBadArgument(() => sign(keys.secretKey, asUint8));
    expectBadArgument(() =>
      verify(keys.publicKey, asBuffer, Buffer.alloc(64))
    );
    expectBadArgument(() =>
      verify(keys.publicKey, asUint8, Buffer.alloc(64))
    );
  });

  test("sign and verify reject 64-byte Buffer and Uint8Array messages", () => {
    const keys = keypair();
    const asBuffer = Buffer.concat([message, Buffer.alloc(32, 0x01)]);
    const asUint8 = new Uint8Array(64);
    asUint8.set(message);
    asUint8.fill(0x01, 32);

    expect(asBuffer.length).toBe(64);
    expect(asUint8.length).toBe(64);

    expectBadArgument(() => sign(keys.secretKey, asBuffer));
    expectBadArgument(() => sign(keys.secretKey, asUint8));
    expectBadArgument(() =>
      verify(keys.publicKey, asBuffer, Buffer.alloc(64))
    );
    expectBadArgument(() =>
      verify(keys.publicKey, asUint8, Buffer.alloc(64))
    );
  });

  test("valid 32-byte signature fails verify against 33-byte prefix concat", () => {
    const keys = keypair();
    const signature = sign(keys.secretKey, message);
    const longer = Buffer.concat([message, Buffer.from([0x00])]);

    expect(longer.length).toBe(33);
    expect(() => {
      verify(keys.publicKey, longer, signature);
    }).toThrow(PqcError);
  });

  test("valid 32-byte signature fails verify against 64-byte prefix-sharing buffer", () => {
    const keys = keypair();
    const signature = sign(keys.secretKey, message);
    const longer = Buffer.concat([message, Buffer.alloc(32, 0x01)]);

    expect(longer.length).toBe(64);
    expect(() => {
      verify(keys.publicKey, longer, signature);
    }).toThrow(PqcError);
  });

  test("32-byte sign and verify still work", () => {
    const keys = keypair();
    expect(message.length).toBe(32);

    const signature = sign(keys.secretKey, message);
    expect(signature.bytes.length).toBe(signatureSize(algorithm));

    expect(() => {
      verify(keys.publicKey, message, signature);
    }).not.toThrow();

    expect(() => {
      verify(keys.publicKey, message, signature.bytes);
    }).not.toThrow();
  });
});
