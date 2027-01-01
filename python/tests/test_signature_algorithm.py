"""MED-5: verify rejects Signature.algorithm mismatch."""

import sys
import unittest
from pathlib import Path

_ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(Path(__file__).parent.parent))
sys.path.insert(0, str(_ROOT / "tests" / "vectors" / "python"))

import bitcoinpqc
from bitcoinpqc import Algorithm, Signature
from secp256k1_bip340_golden_vectors import (
    SECP256K1_BIP340_ROW0_MESSAGE,
    SECP256K1_BIP340_ROW0_SECRET,
)


class TestSignatureAlgorithmMismatch(unittest.TestCase):
    def test_verify_rejects_signature_algorithm_mismatch(self):
        keypair = bitcoinpqc.keygen(
            Algorithm.SECP256K1_SCHNORR, SECP256K1_BIP340_ROW0_SECRET
        )
        signature = bitcoinpqc.sign(
            Algorithm.SECP256K1_SCHNORR,
            keypair.secret_key,
            SECP256K1_BIP340_ROW0_MESSAGE,
        )
        mismatched = Signature(
            Algorithm.ML_DSA_44, raw_signature=signature.signature
        )
        with self.assertRaises(ValueError):
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                keypair.public_key,
                SECP256K1_BIP340_ROW0_MESSAGE,
                mismatched,
            )

    def test_verify_accepts_matching_signature_algorithm(self):
        keypair = bitcoinpqc.keygen(
            Algorithm.SECP256K1_SCHNORR, SECP256K1_BIP340_ROW0_SECRET
        )
        signature = bitcoinpqc.sign(
            Algorithm.SECP256K1_SCHNORR,
            keypair.secret_key,
            SECP256K1_BIP340_ROW0_MESSAGE,
        )
        self.assertTrue(
            bitcoinpqc.verify(
                Algorithm.SECP256K1_SCHNORR,
                keypair.public_key,
                SECP256K1_BIP340_ROW0_MESSAGE,
                signature,
            )
        )


if __name__ == "__main__":
    unittest.main()
