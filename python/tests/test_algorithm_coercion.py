"""HIGH-1: algorithm must be a non-bool int in {0, 1, 2} before any FFI."""

import sys
import unittest
from pathlib import Path

_ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(Path(__file__).parent.parent))
sys.path.insert(0, str(_ROOT / "tests" / "vectors" / "python"))

import bitcoinpqc
from bitcoinpqc import Algorithm
from secp256k1_bip340_golden_vectors import (
    SECP256K1_BIP340_ROW0_MESSAGE,
    SECP256K1_BIP340_ROW0_SECRET,
)


class TestAlgorithmCoercion(unittest.TestCase):
    """NaN/None/True/floats/1<<32 must not coerce to a valid algorithm id."""

    def _assert_rejects_algorithm(self, algorithm):
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.public_key_size(algorithm)
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.secret_key_size(algorithm)
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.signature_size(algorithm)
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.keygen(algorithm, SECP256K1_BIP340_ROW0_SECRET)
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.sign(
                algorithm,
                SECP256K1_BIP340_ROW0_SECRET,
                SECP256K1_BIP340_ROW0_MESSAGE,
            )
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.verify(
                algorithm,
                b"\x00" * 32,
                SECP256K1_BIP340_ROW0_MESSAGE,
                b"\x00" * 64,
            )

    def test_rejects_algorithm_true(self):
        self._assert_rejects_algorithm(True)

    def test_rejects_algorithm_false(self):
        self._assert_rejects_algorithm(False)

    def test_rejects_algorithm_none(self):
        self._assert_rejects_algorithm(None)

    def test_rejects_algorithm_float(self):
        self._assert_rejects_algorithm(0.5)

    def test_rejects_algorithm_float_zero(self):
        self._assert_rejects_algorithm(0.0)

    def test_rejects_algorithm_nan(self):
        self._assert_rejects_algorithm(float("nan"))

    def test_rejects_algorithm_1_shifted_32(self):
        self._assert_rejects_algorithm(1 << 32)

    def test_rejects_algorithm_one_plus_1_shifted_32(self):
        self._assert_rejects_algorithm(1 + (1 << 32))

    def test_rejects_algorithm_str_zero(self):
        self._assert_rejects_algorithm("0")

    def test_sign_rejects_1_shifted_32_with_64_byte_message(self):
        """1<<32 must not skip the exact-32 guard and FFI-truncate to Schnorr."""
        keypair = bitcoinpqc.keygen(
            Algorithm.SECP256K1_SCHNORR, SECP256K1_BIP340_ROW0_SECRET
        )
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.sign(
                1 << 32,
                keypair.secret_key,
                b"\x42" * 64,
            )

    def test_verify_rejects_1_shifted_32_with_64_byte_message(self):
        keypair = bitcoinpqc.keygen(
            Algorithm.SECP256K1_SCHNORR, SECP256K1_BIP340_ROW0_SECRET
        )
        signature = bitcoinpqc.sign(
            Algorithm.SECP256K1_SCHNORR,
            keypair.secret_key,
            SECP256K1_BIP340_ROW0_MESSAGE,
        )
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.verify(
                1 << 32,
                keypair.public_key,
                SECP256K1_BIP340_ROW0_MESSAGE + b"\x00" * 32,
                signature,
            )

    def test_accepts_algorithm_enum_and_wire_ints(self):
        self.assertEqual(bitcoinpqc.public_key_size(Algorithm.SECP256K1_SCHNORR), 32)
        self.assertEqual(bitcoinpqc.public_key_size(0), 32)
        self.assertEqual(bitcoinpqc.public_key_size(1), 1312)
        self.assertEqual(bitcoinpqc.public_key_size(2), 32)


if __name__ == "__main__":
    unittest.main()
