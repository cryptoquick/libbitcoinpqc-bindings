import { inspect } from "util";
import {
  Algorithm,
  ErrorCode,
  KeyPair,
  PqcError,
  PublicKey,
  SecretKey,
  Signature,
  generateKeyPair,
  publicKeySize,
  secretKeySize,
  sign,
  signatureSize,
  verify,
} from "../src";

import {
  ML_DSA_44_EXPECTED_PK,
  ML_DSA_44_EXPECTED_SIG,
  ML_DSA_44_TEST_ENTROPY,
  ML_DSA_44_TEST_MESSAGE,
} from "../../tests/vectors/nodejs/ml_dsa_44_golden_vectors";
import {
  SECP256K1_BIP340_ROW0_EXPECTED_PK,
  SECP256K1_BIP340_ROW0_EXPECTED_SIG,
  SECP256K1_BIP340_ROW0_MESSAGE,
  SECP256K1_BIP340_ROW0_SECRET,
} from "../../tests/vectors/nodejs/secp256k1_bip340_golden_vectors";
import {
  SLH_DSA_SHA2_EXPECTED_PK,
  SLH_DSA_SHA2_EXPECTED_SIG,
  SLH_DSA_SHA2_TEST_ENTROPY,
  SLH_DSA_SHA2_TEST_MESSAGE,
} from "../../tests/vectors/nodejs/slh_dsa_sha2_golden_vectors";

function expectBadArgument(fn: () => unknown): void {
  try {
    fn();
    throw new Error("expected PqcError BAD_ARGUMENT");
  } catch (err) {
    expect(err).toBeInstanceOf(PqcError);
    expect((err as PqcError).code).toBe(ErrorCode.BAD_ARGUMENT);
  }
}

describe("Bitcoin PQC", () => {
  function getRandomBytes(size: number): Uint8Array {
    const bytes = new Uint8Array(size);
    for (let i = 0; i < size; i++) {
      bytes[i] = Math.floor(Math.random() * 256);
    }
    return bytes;
  }

  function e2eAlgorithm(
    algorithm: Algorithm,
    message: Uint8Array,
    tamperedMessage: Uint8Array
  ): void {
    const entropySize = algorithm === Algorithm.SECP256K1_SCHNORR ? 32 : 128;
    const randomData = getRandomBytes(entropySize);
    const keypair = generateKeyPair(algorithm, randomData);

    expect(keypair.publicKey.bytes.length).toBe(publicKeySize(algorithm));
    expect(keypair.secretKey.bytes.length).toBe(secretKeySize(algorithm));

    const signature = sign(keypair.secretKey, message);

    expect(signature.bytes.length).toBe(signatureSize(algorithm));

    expect(() => {
      verify(keypair.publicKey, message, signature);
    }).not.toThrow();

    expect(() => {
      verify(keypair.publicKey, message, signature.bytes);
    }).not.toThrow();

    expect(() => {
      verify(keypair.publicKey, tamperedMessage, signature);
    }).toThrow(PqcError);
  }

  test("algorithm enum wire values", () => {
    expect(Algorithm.SECP256K1_SCHNORR).toBe(0);
    expect(Algorithm.ML_DSA_44).toBe(1);
    expect(Algorithm.SLH_DSA_SHA2_128S).toBe(2);
  });

  describe("key sizes", () => {
    test("should report correct key sizes for each algorithm", () => {
      expect(publicKeySize(Algorithm.SECP256K1_SCHNORR)).toBe(32);
      expect(secretKeySize(Algorithm.SECP256K1_SCHNORR)).toBe(32);
      expect(signatureSize(Algorithm.SECP256K1_SCHNORR)).toBe(64);

      expect(publicKeySize(Algorithm.ML_DSA_44)).toBe(1312);
      expect(secretKeySize(Algorithm.ML_DSA_44)).toBe(2560);
      expect(signatureSize(Algorithm.ML_DSA_44)).toBe(2420);

      expect(publicKeySize(Algorithm.SLH_DSA_SHA2_128S)).toBe(32);
      expect(secretKeySize(Algorithm.SLH_DSA_SHA2_128S)).toBe(64);
      expect(signatureSize(Algorithm.SLH_DSA_SHA2_128S)).toBe(7856);
    });
  });

  describe("SECP256K1_SCHNORR", () => {
    const algorithm = Algorithm.SECP256K1_SCHNORR;

    test("BIP-340 row 0 keygen sign verify", () => {
      const keypair = generateKeyPair(algorithm, SECP256K1_BIP340_ROW0_SECRET);

      expect(Buffer.from(keypair.publicKey.bytes)).toEqual(
        Buffer.from(SECP256K1_BIP340_ROW0_EXPECTED_PK)
      );
      expect(Buffer.from(keypair.secretKey.bytes)).toEqual(
        Buffer.from(SECP256K1_BIP340_ROW0_SECRET)
      );

      const signature = sign(keypair.secretKey, SECP256K1_BIP340_ROW0_MESSAGE);

      expect(signature.bytes.length).toBe(signatureSize(algorithm));

      expect(() => {
        verify(keypair.publicKey, SECP256K1_BIP340_ROW0_MESSAGE, signature);
      }).not.toThrow();

      const tamperedMessage = Buffer.from(SECP256K1_BIP340_ROW0_MESSAGE);
      tamperedMessage[31] ^= 0x01;

      expect(() => {
        verify(keypair.publicKey, tamperedMessage, signature);
      }).toThrow(PqcError);
    });

    test("BIP-340 row 0 golden signature", () => {
      const keypair = generateKeyPair(algorithm, SECP256K1_BIP340_ROW0_SECRET);
      const signature = sign(keypair.secretKey, SECP256K1_BIP340_ROW0_MESSAGE);

      expect(Buffer.from(signature.bytes)).toEqual(
        Buffer.from(SECP256K1_BIP340_ROW0_EXPECTED_SIG)
      );
    });

    test("should generate keypair, sign and verify", () => {
      const message = SECP256K1_BIP340_ROW0_MESSAGE;
      const tamperedMessage = Buffer.from(message);
      tamperedMessage[31] ^= 0x01;

      e2eAlgorithm(algorithm, message, tamperedMessage);
    });

    test("rejects bad inputs", () => {
      expect(() => {
        generateKeyPair(algorithm, getRandomBytes(31));
      }).toThrow(PqcError);

      expect(() => {
        generateKeyPair(algorithm, Buffer.alloc(32, 0));
      }).toThrow(PqcError);

      const keypair = generateKeyPair(algorithm, SECP256K1_BIP340_ROW0_SECRET);

      expect(() => {
        sign(keypair.secretKey, getRandomBytes(31));
      }).toThrow(PqcError);
    });
  });

  describe("ML-DSA-44 (Dilithium)", () => {
    const algorithm = Algorithm.ML_DSA_44;

    test("golden vectors match libbitcoinpqc reference", () => {
      const keypair = generateKeyPair(algorithm, ML_DSA_44_TEST_ENTROPY);

      expect(Buffer.from(keypair.publicKey.bytes)).toEqual(
        Buffer.from(ML_DSA_44_EXPECTED_PK)
      );

      const message = new TextEncoder().encode(ML_DSA_44_TEST_MESSAGE);
      const signature = sign(keypair.secretKey, message);

      expect(Buffer.from(signature.bytes)).toEqual(
        Buffer.from(ML_DSA_44_EXPECTED_SIG)
      );

      expect(() => {
        verify(keypair.publicKey, message, signature);
      }).not.toThrow();
    });

    test("should generate keypair, sign and verify", () => {
      const message = new TextEncoder().encode("Hello, Bitcoin PQC!");
      const tamperedMessage = new TextEncoder().encode("Bad message!");

      e2eAlgorithm(algorithm, message, tamperedMessage);
    });
  });

  describe("SLH-DSA-SHA2-128s (SPHINCS+)", () => {
    const algorithm = Algorithm.SLH_DSA_SHA2_128S;

    test("should generate keypair, sign and verify", () => {
      const message = new TextEncoder().encode("Hello, Bitcoin PQC!");
      const tamperedMessage = new TextEncoder().encode("Bad message!");

      e2eAlgorithm(algorithm, message, tamperedMessage);
    });

    test("golden vectors match libbitcoinpqc reference", () => {
      const keypair = generateKeyPair(algorithm, SLH_DSA_SHA2_TEST_ENTROPY);

      expect(Buffer.from(keypair.publicKey.bytes)).toEqual(
        Buffer.from(SLH_DSA_SHA2_EXPECTED_PK)
      );

      const message = new TextEncoder().encode(SLH_DSA_SHA2_TEST_MESSAGE);
      const signature = sign(keypair.secretKey, message);

      expect(Buffer.from(signature.bytes)).toEqual(
        Buffer.from(SLH_DSA_SHA2_EXPECTED_SIG)
      );

      expect(() => {
        verify(keypair.publicKey, message, signature);
      }).not.toThrow();

      const tamperedMessage = new TextEncoder().encode(
        SLH_DSA_SHA2_TEST_MESSAGE + "!"
      );
      expect(() => {
        verify(keypair.publicKey, tamperedMessage, signature);
      }).toThrow(PqcError);
    });
  });

  describe("error conditions", () => {
    test("should throw on invalid input", () => {
      expect(() => {
        const randomData = getRandomBytes(128);
        generateKeyPair(99 as Algorithm, randomData);
      }).toThrow(PqcError);

      expect(() => {
        const randomData = getRandomBytes(16);
        generateKeyPair(Algorithm.ML_DSA_44, randomData);
      }).toThrow(PqcError);

      expect(() => {
        generateKeyPair(Algorithm.SECP256K1_SCHNORR, getRandomBytes(31));
      }).toThrow(PqcError);
    });
  });

  describe("algorithm integer checks", () => {
    const entropy = SECP256K1_BIP340_ROW0_SECRET;
    const beyondUint32 = 2 ** 32;
    const badAlgorithms: unknown[] = [
      Number.NaN,
      null,
      undefined,
      0.5,
      1.5,
      beyondUint32,
    ];

    test("NaN, null, undefined, floats, and 1<<32 throw BAD_ARGUMENT", () => {
      for (const algorithm of badAlgorithms) {
        const typed = algorithm as Algorithm;
        expectBadArgument(() => publicKeySize(typed));
        expectBadArgument(() => secretKeySize(typed));
        expectBadArgument(() => signatureSize(typed));
        expectBadArgument(() => generateKeyPair(typed, entropy));
        expectBadArgument(() => new PublicKey(typed, entropy));
        expectBadArgument(() => new SecretKey(typed, entropy));
        expectBadArgument(() => new Signature(typed, Buffer.alloc(64)));
      }
    });

    test("verify rejects coerced algorithm values that would alias Schnorr", () => {
      const keys = generateKeyPair(
        Algorithm.SECP256K1_SCHNORR,
        SECP256K1_BIP340_ROW0_SECRET
      );
      const signature = sign(keys.secretKey, SECP256K1_BIP340_ROW0_MESSAGE);
      const msg64 = Buffer.concat([
        SECP256K1_BIP340_ROW0_MESSAGE,
        Buffer.alloc(32, 0x01),
      ]);
      const pk = new PublicKey(
        Algorithm.SECP256K1_SCHNORR,
        keys.publicKey.bytes
      );

      for (const algorithm of [Number.NaN, 0.5, beyondUint32]) {
        (pk as { algorithm: number }).algorithm = algorithm;
        expectBadArgument(() =>
          verify(pk, msg64, signature)
        );
      }
    });
  });

  describe("verify Signature.algorithm mismatch", () => {
    test("rejects a Signature whose algorithm does not match the public key", () => {
      const schnorr = generateKeyPair(
        Algorithm.SECP256K1_SCHNORR,
        SECP256K1_BIP340_ROW0_SECRET
      );
      const signature = sign(schnorr.secretKey, SECP256K1_BIP340_ROW0_MESSAGE);
      const mismatched = new Signature(Algorithm.ML_DSA_44, signature.bytes);

      expectBadArgument(() =>
        verify(schnorr.publicKey, SECP256K1_BIP340_ROW0_MESSAGE, mismatched)
      );
    });
  });

  describe("SecretKey inspect redaction", () => {
    test("util.inspect does not print SecretKey bytes", () => {
      const distinctive = Uint8Array.from(
        { length: 32 },
        (_, i) => 0xa1 + (i % 13)
      );
      const secretKey = new SecretKey(
        Algorithm.SECP256K1_SCHNORR,
        distinctive
      );
      const publicKey = new PublicKey(
        Algorithm.SECP256K1_SCHNORR,
        new Uint8Array(32).fill(0xcd)
      );
      const keypair = new KeyPair(publicKey, secretKey);
      const leakedVec = Array.from(distinctive).join(", ");
      const leakedHex = Buffer.from(distinctive).toString("hex");

      const inspectedKey = inspect(secretKey);
      const inspectedPair = inspect(keypair);

      expect(inspectedKey).toContain("REDACTED");
      expect(inspectedKey).not.toContain(leakedHex);
      expect(inspectedKey).not.toContain(leakedVec);
      expect(inspectedPair).toContain("REDACTED");
      expect(inspectedPair).not.toContain(leakedHex);
      expect(inspectedPair).not.toContain(leakedVec);
    });
  });
});

describe("native addon algorithm checks", () => {
  const native = require("../build/Release/bitcoinpqc") as {
    bitcoin_pqc_public_key_size: (algorithm: unknown) => number;
    bitcoin_pqc_secret_key_size: (algorithm: unknown) => number;
    bitcoin_pqc_signature_size: (algorithm: unknown) => number;
    bitcoin_pqc_keygen: (algorithm: unknown, randomData: Uint8Array) => unknown;
    bitcoin_pqc_sign: (
      algorithm: unknown,
      secretKey: Uint8Array,
      message: Uint8Array
    ) => unknown;
    bitcoin_pqc_verify: (
      algorithm: unknown,
      publicKey: Uint8Array,
      message: Uint8Array,
      signature: Uint8Array
    ) => unknown;
  };
  const pk = Buffer.alloc(32);
  const sk = Buffer.alloc(32);
  const msg = Buffer.alloc(32);
  const sig = Buffer.alloc(64);
  const beyondUint32 = 2 ** 32;
  const badAlgorithms: unknown[] = [
    Number.NaN,
    null,
    undefined,
    0.5,
    beyondUint32,
  ];

  test("NaN, null, undefined, floats, and 1<<32 throw before FFI", () => {
    for (const algorithm of badAlgorithms) {
      expect(() => native.bitcoin_pqc_public_key_size(algorithm)).toThrow();
      expect(() => native.bitcoin_pqc_secret_key_size(algorithm)).toThrow();
      expect(() => native.bitcoin_pqc_signature_size(algorithm)).toThrow();
      expect(() => native.bitcoin_pqc_keygen(algorithm, pk)).toThrow();
      expect(() => native.bitcoin_pqc_sign(algorithm, sk, msg)).toThrow();
      expect(() => native.bitcoin_pqc_verify(algorithm, pk, msg, sig)).toThrow();
    }
  });
});