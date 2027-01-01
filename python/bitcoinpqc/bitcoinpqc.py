"""
Bitcoin PQC Python Bindings

This module provides Python bindings for the libbitcoinpqc C library.
"""

import ctypes
import ctypes.util
import enum
import os
import platform
from pathlib import Path
from typing import Optional, Tuple, Union, List


def _library_names():
    if platform.system() == "Windows":
        return ["bitcoinpqc.dll"]
    if platform.system() == "Darwin":
        return ["libbitcoinpqc.dylib", "libbitcoinpqc.so"]
    return ["libbitcoinpqc.so", "libbitcoinpqc.dylib"]


def _env_library_dirs():
    chunks = []
    for key in ("LD_LIBRARY_PATH", "DYLD_LIBRARY_PATH"):
        value = os.environ.get(key)
        if value:
            chunks.append(value)
    if platform.system() == "Windows":
        value = os.environ.get("PATH")
        if value:
            chunks.append(value)
    dirs = []
    seen = set()
    for chunk in chunks:
        for part in chunk.split(os.pathsep):
            if not part:
                continue
            normalized = os.path.normpath(part)
            if normalized in seen:
                continue
            seen.add(normalized)
            dirs.append(Path(part))
    return dirs


def _prefix_library_dirs():
    """$LIBBITCOINPQC_PREFIX/lib and lib64 when those directories exist."""
    prefix = os.environ.get("LIBBITCOINPQC_PREFIX", "").strip()
    if not prefix:
        return []
    dirs = []
    seen = set()
    for name in ("lib", "lib64"):
        path = Path(prefix) / name
        if not path.is_dir():
            continue
        key = os.path.normpath(str(path))
        if key in seen:
            continue
        seen.add(key)
        dirs.append(path)
    return dirs


def _library_search_roots():
    """CMake, flake prefix, and env C library dirs before cargo target/ (Rust cdylib)."""
    repo_root = Path(__file__).resolve().parent.parent.parent
    ordered = []
    ordered.append(repo_root / "build" / "lib")
    ordered.append(repo_root / "build-c" / "bin" / "Debug")
    ordered.extend(_prefix_library_dirs())
    ordered.extend(_env_library_dirs())
    ordered.append(Path("/usr/lib64"))
    ordered.append(Path("/usr/lib/x86_64-linux-gnu"))
    ordered.append(Path("/usr/lib/aarch64-linux-gnu"))
    ordered.append(Path("/usr/lib"))
    ordered.append(Path("/usr/local/lib"))
    ordered.append(Path("/opt/homebrew/lib"))
    ordered.append(repo_root)
    ordered.append(repo_root / "target" / "debug")
    ordered.append(repo_root / "target" / "debug" / "deps")
    ordered.append(repo_root / "target" / "release")
    ordered.append(repo_root / "target" / "release" / "deps")
    unique = []
    seen = set()
    for path in ordered:
        key = os.path.normpath(str(path))
        if key in seen:
            continue
        seen.add(key)
        unique.append(path)
    return unique


def _library_candidates():
    found = []
    seen = set()
    for directory in _library_search_roots():
        for name in _library_names():
            lib_path = directory / name
            if not lib_path.is_file():
                continue
            key = os.path.normpath(str(lib_path))
            if key in seen:
                continue
            seen.add(key)
            found.append(str(lib_path))
    return found


def _find_library():
    """First existing libbitcoinpqc path, or a default soname for the OS loader."""
    candidates = _library_candidates()
    if candidates:
        return candidates[0]
    return "bitcoinpqc"


def _is_cmake_bitcoinpqc_dll(lib_path):
    """True for cmake C bitcoinpqc.dll, not the Rust crate shared library."""
    p = Path(str(lib_path))
    if p.name.lower() != "bitcoinpqc.dll":
        return False
    parts_lower = [part.lower() for part in p.parts]
    if "target" in parts_lower:
        return False
    # Typical CI: .../build-c/bin/Debug/bitcoinpqc.dll
    if "build-c" in parts_lower:
        return True
    normalized = str(p).replace("/", "\\").lower()
    if normalized.endswith("\\bin\\debug\\bitcoinpqc.dll"):
        return True
    return False


# Define enums to match C API
class Algorithm(enum.IntEnum):
    """Algorithm types from bitcoin_pqc_algorithm_t."""
    SECP256K1_SCHNORR = 0
    ML_DSA_44 = 1  # CRYSTALS-Dilithium Level I
    SLH_DSA_SHA2_128S = 2  # SLH-DSA-SHA2-128s (SPHINCS+)


class Error(enum.IntEnum):
    """Error codes from bitcoin_pqc_error_t."""
    OK = 0
    BAD_ARG = -1
    BAD_KEY = -2
    BAD_SIGNATURE = -3
    NOT_IMPLEMENTED = -4


_REQUIRED_FUNCTIONS = (
    "bitcoin_pqc_public_key_size",
    "bitcoin_pqc_secret_key_size",
    "bitcoin_pqc_signature_size",
    "bitcoin_pqc_keygen",
    "bitcoin_pqc_keypair_free",
    "bitcoin_pqc_sign",
    "bitcoin_pqc_signature_free",
    "bitcoin_pqc_verify",
)


def _missing_required_functions(lib):
    return [name for name in _REQUIRED_FUNCTIONS if not hasattr(lib, name)]


def _require_native_functions(lib, loaded_path):
    missing_functions = _missing_required_functions(lib)
    if not missing_functions:
        return
    extra = ""
    if _is_cmake_bitcoinpqc_dll(loaded_path):
        extra = (
            " This is the cmake C bitcoinpqc.dll, but bitcoin_pqc_* symbols"
            " are not exported."
        )
    raise OSError(
        "libbitcoinpqc is missing required functions: "
        f"{', '.join(missing_functions)}. Loaded path: {loaded_path}.{extra}"
    )


def _system_fallback_names():
    names = []
    seen = set()

    def add(name):
        if not name or name in seen:
            return
        seen.add(name)
        names.append(name)

    add(ctypes.util.find_library("bitcoinpqc"))
    if platform.system() == "Windows":
        add("bitcoinpqc.dll")
        add("bitcoinpqc")
        return names
    add("libbitcoinpqc.so")
    add("libbitcoinpqc.dylib")
    add("libbitcoinpqc")
    add("bitcoinpqc")
    return names


def _load_native_library():
    last_exc = None
    last_missing_lib = None
    last_missing_path = None
    probed = set()

    for path in _library_candidates():
        probed.add(path)
        try:
            lib = ctypes.CDLL(path)
        except (OSError, TypeError) as exc:
            last_exc = exc
            continue
        if _missing_required_functions(lib):
            last_missing_lib = lib
            last_missing_path = path
            continue
        return lib, path

    for name in _system_fallback_names():
        if name in probed:
            continue
        try:
            lib = ctypes.CDLL(name)
        except (OSError, TypeError) as exc:
            last_exc = exc
            continue
        if _missing_required_functions(lib):
            last_missing_lib = lib
            last_missing_path = name
            continue
        return lib, name

    if last_missing_lib is not None:
        _require_native_functions(last_missing_lib, last_missing_path)
    raise OSError(
        f"Failed to load libbitcoinpqc from {_find_library()}: {last_exc}; "
        f"also failed with default name: {last_exc}"
    ) from last_exc


_lib, _lib_path = _load_native_library()
_require_native_functions(_lib, _lib_path)


# Define C structures and function prototypes

# KeyPair structure
class _CKeyPair(ctypes.Structure):
    _fields_ = [
        ("algorithm", ctypes.c_int),
        ("public_key", ctypes.c_void_p),
        ("secret_key", ctypes.c_void_p),
        ("public_key_size", ctypes.c_size_t),
        ("secret_key_size", ctypes.c_size_t)
    ]


# Signature structure
class _CSignature(ctypes.Structure):
    _fields_ = [
        ("algorithm", ctypes.c_int),
        ("signature", ctypes.POINTER(ctypes.c_uint8)),
        ("signature_size", ctypes.c_size_t)
    ]


# Define function prototypes
_lib.bitcoin_pqc_public_key_size.argtypes = [ctypes.c_int]
_lib.bitcoin_pqc_public_key_size.restype = ctypes.c_size_t

_lib.bitcoin_pqc_secret_key_size.argtypes = [ctypes.c_int]
_lib.bitcoin_pqc_secret_key_size.restype = ctypes.c_size_t

_lib.bitcoin_pqc_signature_size.argtypes = [ctypes.c_int]
_lib.bitcoin_pqc_signature_size.restype = ctypes.c_size_t

_lib.bitcoin_pqc_keygen.argtypes = [
    ctypes.c_int,
    ctypes.POINTER(_CKeyPair),
    ctypes.POINTER(ctypes.c_uint8),
    ctypes.c_size_t
]
_lib.bitcoin_pqc_keygen.restype = ctypes.c_int

_lib.bitcoin_pqc_keypair_free.argtypes = [ctypes.POINTER(_CKeyPair)]
_lib.bitcoin_pqc_keypair_free.restype = None

_lib.bitcoin_pqc_sign.argtypes = [
    ctypes.c_int,
    ctypes.POINTER(ctypes.c_uint8),
    ctypes.c_size_t,
    ctypes.POINTER(ctypes.c_uint8),
    ctypes.c_size_t,
    ctypes.POINTER(_CSignature)
]
_lib.bitcoin_pqc_sign.restype = ctypes.c_int

_lib.bitcoin_pqc_signature_free.argtypes = [ctypes.POINTER(_CSignature)]
_lib.bitcoin_pqc_signature_free.restype = None

_lib.bitcoin_pqc_verify.argtypes = [
    ctypes.c_int,
    ctypes.POINTER(ctypes.c_uint8),
    ctypes.c_size_t,
    ctypes.POINTER(ctypes.c_uint8),
    ctypes.c_size_t,
    ctypes.POINTER(ctypes.c_uint8),
    ctypes.c_size_t
]
_lib.bitcoin_pqc_verify.restype = ctypes.c_int


# Python wrapper classes

class KeyPair:
    """Bitcoin PQC key pair wrapper."""

    def __init__(self, algorithm: Algorithm, keypair: _CKeyPair):
        """Initialize from a C keypair structure."""
        self.algorithm = algorithm
        self._keypair = keypair

        # Extract public and secret keys
        if keypair.public_key and keypair.public_key_size > 0:
            public_key = (ctypes.c_uint8 * keypair.public_key_size)()
            ctypes.memmove(public_key, keypair.public_key, keypair.public_key_size)
            self.public_key = bytes(public_key)
        else:
            self.public_key = b''

        if keypair.secret_key and keypair.secret_key_size > 0:
            secret_key = (ctypes.c_uint8 * keypair.secret_key_size)()
            try:
                ctypes.memmove(secret_key, keypair.secret_key, keypair.secret_key_size)
                self.secret_key = bytes(secret_key)
            finally:
                ctypes.memset(secret_key, 0, ctypes.sizeof(secret_key))
        else:
            self.secret_key = b''

    def __del__(self):
        """Free C resources."""
        try:
            if hasattr(self, '_keypair'):
                _lib.bitcoin_pqc_keypair_free(ctypes.byref(self._keypair))
                del self._keypair
        except (AttributeError, TypeError):
            # Library might already be unloaded during interpreter shutdown
            pass


class Signature:
    """Bitcoin PQC signature wrapper."""

    def __init__(self, algorithm: Algorithm, signature: Optional[_CSignature] = None, raw_signature: Optional[bytes] = None):
        """Initialize from either a C signature structure or raw bytes."""
        self.algorithm = algorithm
        self._signature = signature

        if signature:
            # Extract signature bytes
            if signature.signature and signature.signature_size > 0:
                sig_buffer = (ctypes.c_uint8 * signature.signature_size)()
                ctypes.memmove(sig_buffer, signature.signature, signature.signature_size)
                self.signature = bytes(sig_buffer)
            else:
                self.signature = b''
        elif raw_signature:
            self.signature = raw_signature
        else:
            raise ValueError("Must provide either signature or raw_signature")

    def __del__(self):
        """Free C resources."""
        try:
            if hasattr(self, '_signature') and self._signature:
                _lib.bitcoin_pqc_signature_free(ctypes.byref(self._signature))
                del self._signature
        except (AttributeError, TypeError):
            # Library might already be unloaded during interpreter shutdown
            pass


# API Functions

def _coerce_algorithm(algorithm) -> Algorithm:
    """Reject bool/NaN/None/floats and ints outside {0, 1, 2} before FFI."""
    if not isinstance(algorithm, int) or isinstance(algorithm, bool):
        raise TypeError(
            "algorithm must be a non-bool int in {0, 1, 2}, "
            f"got {type(algorithm).__name__}"
        )
    try:
        return Algorithm(algorithm)
    except ValueError as exc:
        raise ValueError(
            f"algorithm must be one of {{0, 1, 2}}, got {algorithm!r}"
        ) from exc


def _buffer_as_bytes(data, name: str) -> bytes:
    """Copy a 1-d itemsize-1 buffer; reject uint16 views and other non-bytes."""
    if isinstance(data, (bytes, bytearray)):
        return bytes(data)
    try:
        mv = memoryview(data)
    except TypeError as exc:
        raise TypeError(
            f"{name} must be a bytes-like object with itemsize 1"
        ) from exc
    if mv.ndim != 1:
        raise TypeError(f"{name} must be a 1-dimensional bytes-like object")
    if mv.itemsize != 1:
        raise TypeError(
            f"{name} must have itemsize 1; got itemsize={mv.itemsize} "
            f"(nbytes={mv.nbytes})"
        )
    return mv.tobytes()


def public_key_size(algorithm: Algorithm) -> int:
    """Get the public key size for an algorithm."""
    algorithm = _coerce_algorithm(algorithm)
    return _lib.bitcoin_pqc_public_key_size(algorithm)


def secret_key_size(algorithm: Algorithm) -> int:
    """Get the secret key size for an algorithm."""
    algorithm = _coerce_algorithm(algorithm)
    return _lib.bitcoin_pqc_secret_key_size(algorithm)


def signature_size(algorithm: Algorithm) -> int:
    """Get the signature size for an algorithm."""
    algorithm = _coerce_algorithm(algorithm)
    return _lib.bitcoin_pqc_signature_size(algorithm)


def _min_keygen_entropy_size(algorithm: Algorithm) -> int:
    """Minimum entropy length required for key generation."""
    if algorithm == Algorithm.SECP256K1_SCHNORR:
        return 32
    return 128


def keygen(algorithm: Algorithm, random_data: bytes) -> KeyPair:
    """Generate a key pair."""
    algorithm = _coerce_algorithm(algorithm)
    random_data = _buffer_as_bytes(random_data, "random_data")
    min_size = _min_keygen_entropy_size(algorithm)
    if len(random_data) < min_size:
        raise ValueError(
            f"Random data must be at least {min_size} bytes for {algorithm.name}"
        )

    random_buffer = (ctypes.c_uint8 * len(random_data)).from_buffer_copy(random_data)
    keypair = _CKeyPair()
    try:
        result = _lib.bitcoin_pqc_keygen(
            algorithm,
            ctypes.byref(keypair),
            random_buffer,
            len(random_data)
        )

        if result != Error.OK:
            raise Exception(f"Key generation failed with error code: {result}")

        return KeyPair(algorithm, keypair)
    finally:
        ctypes.memset(random_buffer, 0, ctypes.sizeof(random_buffer))


def sign(algorithm: Algorithm, secret_key: bytes, message: bytes) -> Signature:
    """Sign a message."""
    algorithm = _coerce_algorithm(algorithm)
    secret_key = _buffer_as_bytes(secret_key, "secret_key")
    message = _buffer_as_bytes(message, "message")
    if algorithm == Algorithm.SECP256K1_SCHNORR and len(message) != 32:
        raise ValueError(
            "Message must be exactly 32 bytes for SECP256K1_SCHNORR (BIP-340 message hash)"
        )

    secret_buffer = (ctypes.c_uint8 * len(secret_key)).from_buffer_copy(secret_key)
    try:
        message_buffer = (ctypes.c_uint8 * len(message)).from_buffer_copy(message)
        signature = _CSignature()

        result = _lib.bitcoin_pqc_sign(
            algorithm,
            secret_buffer,
            len(secret_key),
            message_buffer,
            len(message),
            ctypes.byref(signature)
        )

        if result != Error.OK:
            raise Exception(f"Signing failed with error code: {result}")

        return Signature(algorithm, signature)
    finally:
        ctypes.memset(secret_buffer, 0, ctypes.sizeof(secret_buffer))


def verify(algorithm: Algorithm, public_key: bytes, message: bytes, signature: Union[Signature, bytes]) -> bool:
    """Verify a signature."""
    algorithm = _coerce_algorithm(algorithm)
    public_key = _buffer_as_bytes(public_key, "public_key")
    message = _buffer_as_bytes(message, "message")
    if algorithm == Algorithm.SECP256K1_SCHNORR and len(message) != 32:
        raise ValueError(
            "Message must be exactly 32 bytes for SECP256K1_SCHNORR (BIP-340 message hash)"
        )

    if isinstance(signature, Signature):
        sig_alg = _coerce_algorithm(signature.algorithm)
        if sig_alg != algorithm:
            raise ValueError(
                "Signature.algorithm does not match verify algorithm: "
                f"{sig_alg!r} != {algorithm!r}"
            )
        sig_bytes = signature.signature
    else:
        sig_bytes = signature

    sig_bytes = _buffer_as_bytes(sig_bytes, "signature")
    public_buffer = (ctypes.c_uint8 * len(public_key)).from_buffer_copy(public_key)
    message_buffer = (ctypes.c_uint8 * len(message)).from_buffer_copy(message)
    sig_buffer = (ctypes.c_uint8 * len(sig_bytes)).from_buffer_copy(sig_bytes)

    result = _lib.bitcoin_pqc_verify(
        algorithm,
        public_buffer,
        len(public_key),
        message_buffer,
        len(message),
        sig_buffer,
        len(sig_bytes)
    )

    return result == Error.OK
