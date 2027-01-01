import unittest
import sys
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


class TestSchnorrMsgLen(unittest.TestCase):
    """SECP256K1_SCHNORR sign/verify require an exact 32-byte BIP-340 message hash."""

    def setUp(self):
        self.keypair = bitcoinpqc.keygen(
            Algorithm.SECP256K1_SCHNORR, SECP256K1_BIP340_ROW0_SECRET
        )
        self.message = SECP256K1_BIP340_ROW0_MESSAGE
        self.assertEqual(len(self.message), 32)

    def test_sign_rejects_0_byte_message(self):
        with self.assertRaises(ValueError):
            bitcoinpqc.sign(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.secret_key,
                b"",
            )

    def test_sign_rejects_31_byte_message(self):
        with self.assertRaises(ValueError):
            bitcoinpqc.sign(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.secret_key,
                b"\xcd" * 31,
            )

    def test_sign_rejects_33_byte_message(self):
        with self.assertRaises(ValueError):
            bitcoinpqc.sign(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.secret_key,
                b"\xab" * 33,
            )

    def test_sign_rejects_64_byte_message(self):
        with self.assertRaises(ValueError):
            bitcoinpqc.sign(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.secret_key,
                b"\xcd" * 64,
            )

    def test_verify_rejects_0_byte_message(self):
        with self.assertRaises(ValueError):
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.public_key,
                b"",
                b"\x00" * 64,
            )

    def test_verify_rejects_31_byte_message(self):
        with self.assertRaises(ValueError):
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.public_key,
                b"\xcd" * 31,
                b"\x00" * 64,
            )

    def test_verify_rejects_33_byte_message(self):
        with self.assertRaises(ValueError):
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.public_key,
                b"\xab" * 33,
                b"\x00" * 64,
            )

    def test_verify_rejects_64_byte_message(self):
        with self.assertRaises(ValueError):
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.public_key,
                b"\xcd" * 64,
                b"\x00" * 64,
            )

    def test_verify_fails_against_message_plus_zero(self):
        signature = bitcoinpqc.sign(
            Algorithm.SECP256K1_SCHNORR,
            self.keypair.secret_key,
            self.message,
        )
        with self.assertRaises(ValueError):
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.public_key,
                self.message + b"\x00",
                signature,
            )

    def test_verify_fails_against_message_plus_32_ones(self):
        signature = bitcoinpqc.sign(
            Algorithm.SECP256K1_SCHNORR,
            self.keypair.secret_key,
            self.message,
        )
        with self.assertRaises(ValueError):
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.public_key,
                self.message + b"\x01" * 32,
                signature,
            )

    def test_sign_verify_succeeds_for_32_byte_message(self):
        signature = bitcoinpqc.sign(
            Algorithm.SECP256K1_SCHNORR,
            self.keypair.secret_key,
            self.message,
        )
        self.assertTrue(
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                self.keypair.public_key,
                self.message,
                signature,
            )
        )


if __name__ == "__main__":
    unittest.main()
