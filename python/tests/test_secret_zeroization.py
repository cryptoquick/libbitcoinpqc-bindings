"""HIGH-3: temporary ctypes secret arrays are memset in try/finally."""

import inspect
import sys
import unittest
from unittest import mock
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


def _memset_zero_sizes(calls):
    return [size for _dst, value, size in calls if int(value) == 0]


class TestSecretCtypesZeroization(unittest.TestCase):
    def test_sign_source_memsets_secret_in_try_finally(self):
        src = inspect.getsource(bitcoinpqc.bitcoinpqc.sign)
        self.assertIn("try:", src)
        self.assertIn("finally:", src)
        self.assertIn("ctypes.memset", src)

    def test_keygen_source_memsets_entropy_in_try_finally(self):
        src = inspect.getsource(bitcoinpqc.bitcoinpqc.keygen)
        self.assertIn("try:", src)
        self.assertIn("finally:", src)
        self.assertIn("ctypes.memset", src)

    def test_keypair_init_source_memsets_secret_in_try_finally(self):
        src = inspect.getsource(bitcoinpqc.KeyPair.__init__)
        self.assertIn("try:", src)
        self.assertIn("finally:", src)
        self.assertIn("ctypes.memset", src)

    def test_sign_memsets_secret_ctypes_buffer(self):
        keypair = bitcoinpqc.keygen(
            Algorithm.SECP256K1_SCHNORR, SECP256K1_BIP340_ROW0_SECRET
        )
        calls = []
        real_memset = bitcoinpqc.bitcoinpqc.ctypes.memset

        def spy_memset(dst, value, size):
            calls.append((dst, int(value), int(size)))
            return real_memset(dst, value, size)

        with mock.patch.object(bitcoinpqc.bitcoinpqc.ctypes, "memset", spy_memset):
            bitcoinpqc.sign(
                Algorithm.SECP256K1_SCHNORR,
                keypair.secret_key,
                SECP256K1_BIP340_ROW0_MESSAGE,
            )
        secret_len = len(keypair.secret_key)
        self.assertIn(
            secret_len,
            _memset_zero_sizes(calls),
            f"expected ctypes.memset of the {secret_len}-byte secret buffer; calls={calls}",
        )

    def test_keygen_memsets_entropy_ctypes_buffer(self):
        calls = []
        real_memset = bitcoinpqc.bitcoinpqc.ctypes.memset

        def spy_memset(dst, value, size):
            calls.append((dst, int(value), int(size)))
            return real_memset(dst, value, size)

        entropy = SECP256K1_BIP340_ROW0_SECRET
        with mock.patch.object(bitcoinpqc.bitcoinpqc.ctypes, "memset", spy_memset):
            bitcoinpqc.keygen(Algorithm.SECP256K1_SCHNORR, entropy)
        self.assertIn(
            len(entropy),
            _memset_zero_sizes(calls),
            f"expected ctypes.memset of the {len(entropy)}-byte entropy buffer; calls={calls}",
        )


if __name__ == "__main__":
    unittest.main()
