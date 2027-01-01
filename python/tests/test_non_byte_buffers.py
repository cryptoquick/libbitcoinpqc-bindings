"""HIGH-2: non-byte itemsize views must not sign or verify as 32-byte Schnorr."""

import array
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


class TestNonByteBuffers(unittest.TestCase):
    def setUp(self):
        self.keypair = bitcoinpqc.keygen(
            Algorithm.SECP256K1_SCHNORR, SECP256K1_BIP340_ROW0_SECRET
        )
        self.message = SECP256K1_BIP340_ROW0_MESSAGE
        self.msg64 = self.message + b"\x00" * 32
        self.assertEqual(len(self.msg64), 64)

    def test_sign_rejects_uint16_memoryview_of_64_byte_buffer(self):
        """A 64-byte uint16 view must not sign as a 32-byte Schnorr hash."""
        mv = memoryview(self.msg64).cast("H")
        self.assertEqual(len(mv), 32)
        self.assertEqual(mv.nbytes, 64)
        self.assertGreater(mv.itemsize, 1)
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.sign(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.secret_key,
                mv,
            )

    def test_verify_rejects_uint16_memoryview_of_64_byte_buffer(self):
        """A 64-byte uint16 view must not verify as a 32-byte Schnorr hash."""
        signature = bitcoinpqc.sign(
            Algorithm.SECP256K1_SCHNORR,
            self.keypair.secret_key,
            self.message,
        )
        mv = memoryview(self.msg64).cast("H")
        self.assertEqual(len(mv), 32)
        self.assertEqual(mv.nbytes, 64)
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.public_key,
                mv,
                signature,
            )

    def test_sign_rejects_uint16_array_of_64_byte_buffer(self):
        arr = array.array("H")
        arr.frombytes(self.msg64)
        self.assertEqual(len(arr), 32)
        self.assertEqual(arr.itemsize, 2)
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.sign(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.secret_key,
                arr,
            )

    def test_verify_rejects_uint16_array_of_64_byte_buffer(self):
        signature = bitcoinpqc.sign(
            Algorithm.SECP256K1_SCHNORR,
            self.keypair.secret_key,
            self.message,
        )
        arr = array.array("H")
        arr.frombytes(self.msg64)
        self.assertEqual(len(arr), 32)
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.public_key,
                arr,
                signature,
            )

    def test_keygen_rejects_uint16_entropy(self):
        entropy64 = SECP256K1_BIP340_ROW0_SECRET + b"\x00" * 32
        mv = memoryview(entropy64).cast("H")
        self.assertEqual(len(mv), 32)
        self.assertEqual(mv.nbytes, 64)
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.keygen(Algorithm.SECP256K1_SCHNORR, mv)

    def test_sign_rejects_uint16_secret_key(self):
        sk64 = self.keypair.secret_key + b"\x00" * 32
        mv = memoryview(sk64).cast("H")
        self.assertEqual(len(mv), 32)
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.sign(Algorithm.SECP256K1_SCHNORR, mv, self.message)

    def test_verify_rejects_uint16_public_key(self):
        signature = bitcoinpqc.sign(
            Algorithm.SECP256K1_SCHNORR,
            self.keypair.secret_key,
            self.message,
        )
        pk64 = self.keypair.public_key + b"\x00" * 32
        mv = memoryview(pk64).cast("H")
        self.assertEqual(len(mv), 32)
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                mv,
                self.message,
                signature,
            )

    def test_verify_rejects_uint16_signature_bytes(self):
        signature = bitcoinpqc.sign(
            Algorithm.SECP256K1_SCHNORR,
            self.keypair.secret_key,
            self.message,
        )
        sig64 = signature.signature
        self.assertEqual(len(sig64), 64)
        mv = memoryview(sig64).cast("H")
        self.assertEqual(len(mv), 32)
        self.assertEqual(mv.nbytes, 64)
        with self.assertRaises((TypeError, ValueError)):
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.public_key,
                self.message,
                mv,
            )

    def test_sign_accepts_byte_memoryview_of_32_bytes(self):
        mv = memoryview(self.message)
        self.assertEqual(mv.itemsize, 1)
        self.assertEqual(mv.nbytes, 32)
        signature = bitcoinpqc.sign(
            Algorithm.SECP256K1_SCHNORR,
            self.keypair.secret_key,
            mv,
        )
        self.assertTrue(
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.public_key,
                self.message,
                signature,
            )
        )

    def test_sign_accepts_bytearray_message(self):
        signature = bitcoinpqc.sign(
            Algorithm.SECP256K1_SCHNORR,
            self.keypair.secret_key,
            bytearray(self.message),
        )
        self.assertTrue(
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.public_key,
                bytearray(self.message),
                signature,
            )
        )


if __name__ == "__main__":
    unittest.main()
