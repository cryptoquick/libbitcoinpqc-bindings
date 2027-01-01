/**
 * Bitcoin PQC WebAssembly Library
 *
 * This module provides a TypeScript/JavaScript wrapper for the Bitcoin PQC
 * WebAssembly library, supporting both browser and Node.js environments.
 */
// Type definitions
export var Algorithm;
(function (Algorithm) {
    /** BIP-340 Schnorr + X-Only - Elliptic Curve Digital Signature Algorithm */
    Algorithm[Algorithm["SECP256K1_SCHNORR"] = 0] = "SECP256K1_SCHNORR";
    /** ML-DSA-44 (CRYSTALS-Dilithium) - Lattice-based signature scheme */
    Algorithm[Algorithm["ML_DSA_44"] = 1] = "ML_DSA_44";
    /** SLH-DSA-SHA2-128s (SPHINCS+) - Hash-based signature scheme */
    Algorithm[Algorithm["SLH_DSA_SHA2_128S"] = 2] = "SLH_DSA_SHA2_128S";
})(Algorithm || (Algorithm = {}));
const MIN_PQC_KEYGEN_ENTROPY = 128;
const MIN_SECP_KEYGEN_ENTROPY = 32;
const MIN_SECP_MESSAGE_LENGTH = 32;
const EXACT_32_MESSAGE = 'Message must be exactly 32 bytes for SECP256K1_SCHNORR (BIP-340 message hash)';
const VALID_ALGORITHMS = new Set([
    Algorithm.SECP256K1_SCHNORR,
    Algorithm.ML_DSA_44,
    Algorithm.SLH_DSA_SHA2_128S,
]);
function minKeygenEntropySize(algorithm) {
    return algorithm === Algorithm.SECP256K1_SCHNORR ? MIN_SECP_KEYGEN_ENTROPY : MIN_PQC_KEYGEN_ENTROPY;
}
function algorithmName(algorithm) {
    return Algorithm[algorithm] ?? String(algorithm);
}
function assertValidAlgorithm(algorithm) {
    if (typeof algorithm !== 'number' ||
        !Number.isInteger(algorithm) ||
        !VALID_ALGORITHMS.has(algorithm)) {
        throw new Error('Algorithm must be an integer in {0, 1, 2}');
    }
}
function assertUint8Array(value, name) {
    if (!(value instanceof Uint8Array)) {
        throw new Error(`${name} must be a Uint8Array`);
    }
}
function heapU8(mod) {
    if (mod.HEAPU8) {
        return mod.HEAPU8;
    }
    return new Uint8Array(mod.HEAP8.buffer, mod.HEAP8.byteOffset, mod.HEAP8.byteLength);
}
function mallocOrThrow(mod, size) {
    const ptr = mod._malloc(size);
    if (ptr === 0) {
        throw new Error('WASM malloc failed');
    }
    return ptr;
}
function copyHeapBytes(mod, ptr, size) {
    return new Uint8Array(heapU8(mod).subarray(ptr, ptr + size));
}
function writeUint32(mod, ptr, value) {
    if (mod.HEAP32) {
        mod.HEAP32[ptr >> 2] = value;
        return;
    }
    const heap = heapU8(mod);
    heap[ptr] = value & 0xff;
    heap[ptr + 1] = (value >> 8) & 0xff;
    heap[ptr + 2] = (value >> 16) & 0xff;
    heap[ptr + 3] = (value >> 24) & 0xff;
}
function zeroAndFree(mod, ptr, length) {
    if (ptr === 0) {
        return;
    }
    heapU8(mod).fill(0, ptr, ptr + length);
    mod._free(ptr);
}
/**
 * BitcoinPQC class - Main interface for the WASM library
 */
export class BitcoinPQC {
    constructor() {
        this.module = null;
        this.initialized = false;
    }
    /**
     * Initialize the WASM module
     * @param config Optional configuration for the module
     * @returns Promise that resolves when the module is ready
     */
    async init(config) {
        if (this.initialized && this.module) {
            return;
        }
        // Dynamic import for browser/node compatibility
        let moduleFactory;
        // Check if we're in a browser environment
        // Use type guards to avoid TypeScript errors
        const hasWindow = typeof globalThis.window !== 'undefined' ||
            (typeof globalThis !== 'undefined' && 'document' in globalThis);
        const isBrowser = hasWindow;
        if (isBrowser) {
            // Browser: Check if Module is available globally (from script tag)
            const globalModule = (typeof globalThis !== 'undefined' ? globalThis.Module : undefined) ||
                (typeof globalThis.window !== 'undefined' ? globalThis.window.Module : undefined);
            if (globalModule) {
                moduleFactory = globalModule;
            }
            else {
                // Try to load via dynamic import (bitcoinpqc.js should be in same directory as dist/index.mjs)
                // Use type assertion to avoid TypeScript error about missing module
                try {
                    const module = await import('./bitcoinpqc.js');
                    moduleFactory = module.default || module;
                }
                catch (error) {
                    throw new Error('bitcoinpqc.js not found. Make sure it is built and accessible. Error: ' + error.message);
                }
            }
        }
        else {
            // Node.js: load Emscripten bitcoinpqc.js as CommonJS. Do not treat it as ESM.
            const { createRequire } = await import('module');
            const require = createRequire(import.meta.url);
            const path = require('path');
            const fs = require('fs');
            const currentFileUrl = import.meta.url;
            const __dirname = path.dirname(currentFileUrl.startsWith('file://')
                ? new URL(currentFileUrl).pathname
                : currentFileUrl);
            const wasmPath = path.join(__dirname, './bitcoinpqc.js');
            if (!fs.existsSync(wasmPath)) {
                throw new Error(`bitcoinpqc.js not found at ${wasmPath}. Make sure to build the WASM module first.`);
            }
            moduleFactory = require(wasmPath);
        }
        // Create module configuration
        const moduleConfig = {
            onRuntimeInitialized: () => {
                if (config?.onRuntimeInitialized) {
                    config.onRuntimeInitialized();
                }
            },
            print: config?.print || ((text) => console.log('WASM:', text)),
            printErr: config?.printErr || ((text) => console.error('WASM Error:', text)),
            getRandomValues: config?.getRandomValues || await this.getDefaultRandomValues(),
        };
        // Initialize module
        this.module = await moduleFactory(moduleConfig);
        this.initialized = true;
    }
    /**
     * Get default random values implementation
     */
    async getDefaultRandomValues() {
        // Check for browser crypto API
        if (typeof globalThis !== 'undefined' && typeof globalThis.crypto !== 'undefined' &&
            typeof globalThis.crypto.getRandomValues === 'function') {
            return (arr) => globalThis.crypto.getRandomValues(arr);
        }
        // Check for window.crypto (browser) - use globalThis to avoid TypeScript errors
        const win = (typeof globalThis !== 'undefined' && globalThis.window) ? globalThis.window : undefined;
        if (win && typeof win.crypto !== 'undefined' && typeof win.crypto.getRandomValues === 'function') {
            return (arr) => win.crypto.getRandomValues(arr);
        }
        // Node.js fallback - use dynamic import for ES module compatibility
        try {
            const { createRequire } = await import('module');
            const require = createRequire(import.meta.url);
            const crypto = require('crypto');
            return (arr) => {
                const randomBytes = crypto.randomBytes(arr.length);
                arr.set(randomBytes);
                return arr;
            };
        }
        catch (error) {
            throw new Error('No random number generator available');
        }
    }
    /**
     * Ensure module is initialized
     */
    ensureInitialized() {
        if (!this.initialized || !this.module) {
            throw new Error('Module not initialized. Call init() first.');
        }
    }
    /**
     * Get public key size for an algorithm
     */
    publicKeySize(algorithm) {
        this.ensureInitialized();
        assertValidAlgorithm(algorithm);
        return this.module.ccall('bitcoin_pqc_public_key_size', 'number', ['number'], [algorithm]);
    }
    /**
     * Get secret key size for an algorithm
     */
    secretKeySize(algorithm) {
        this.ensureInitialized();
        assertValidAlgorithm(algorithm);
        return this.module.ccall('bitcoin_pqc_secret_key_size', 'number', ['number'], [algorithm]);
    }
    /**
     * Get signature size for an algorithm
     */
    signatureSize(algorithm) {
        this.ensureInitialized();
        assertValidAlgorithm(algorithm);
        return this.module.ccall('bitcoin_pqc_signature_size', 'number', ['number'], [algorithm]);
    }
    /**
     * Generate a key pair
     * @param algorithm The algorithm to use
     * @param randomData Entropy for key generation (32 bytes for SECP256K1_SCHNORR, 128 for PQC)
     */
    generateKeypair(algorithm, randomData) {
        this.ensureInitialized();
        assertValidAlgorithm(algorithm);
        assertUint8Array(randomData, 'Random data');
        const mod = this.module;
        const minEntropy = minKeygenEntropySize(algorithm);
        if (randomData.length < minEntropy) {
            throw new Error(`Random data must be at least ${minEntropy} bytes for ${algorithmName(algorithm)}`);
        }
        const randomPtr = mallocOrThrow(mod, randomData.length);
        try {
            heapU8(mod).set(randomData, randomPtr);
            const keypairPtr = mallocOrThrow(mod, 32);
            try {
                const result = mod.ccall('bitcoin_pqc_keygen', 'number', ['number', 'number', 'number', 'number'], [algorithm, keypairPtr, randomPtr, randomData.length]);
                if (result !== 0) {
                    throw new Error(`Key generation failed with error code: ${result}`);
                }
                const publicKeyPtr = this.readUint32(keypairPtr + 4);
                const secretKeyPtr = this.readUint32(keypairPtr + 8);
                const publicKeySize = this.readUint32(keypairPtr + 12);
                const secretKeySize = this.readUint32(keypairPtr + 16);
                const publicKey = copyHeapBytes(mod, publicKeyPtr, publicKeySize);
                const secretKey = copyHeapBytes(mod, secretKeyPtr, secretKeySize);
                mod.ccall('bitcoin_pqc_keypair_free', 'void', ['number'], [keypairPtr]);
                return {
                    publicKey,
                    secretKey,
                    publicKeySize,
                    secretKeySize,
                };
            }
            finally {
                mod._free(keypairPtr);
            }
        }
        finally {
            zeroAndFree(mod, randomPtr, randomData.length);
        }
    }
    /**
     * Sign a message
     * @param secretKey The secret key
     * @param message The message to sign
     * @param algorithm The algorithm to use
     */
    sign(secretKey, message, algorithm) {
        this.ensureInitialized();
        assertValidAlgorithm(algorithm);
        assertUint8Array(secretKey, 'Secret key');
        assertUint8Array(message, 'Message');
        const mod = this.module;
        if (algorithm === Algorithm.SECP256K1_SCHNORR && message.length !== MIN_SECP_MESSAGE_LENGTH) {
            throw new Error(EXACT_32_MESSAGE);
        }
        const secretKeyPtr = mallocOrThrow(mod, secretKey.length);
        try {
            heapU8(mod).set(secretKey, secretKeyPtr);
            const messagePtr = mallocOrThrow(mod, message.length);
            try {
                heapU8(mod).set(message, messagePtr);
                const signaturePtr = mallocOrThrow(mod, 16);
                try {
                    heapU8(mod).fill(0, signaturePtr, signaturePtr + 16);
                    writeUint32(mod, signaturePtr, algorithm);
                    const result = mod.ccall('bitcoin_pqc_sign', 'number', ['number', 'number', 'number', 'number', 'number', 'number'], [algorithm, secretKeyPtr, secretKey.length, messagePtr, message.length, signaturePtr]);
                    if (result !== 0) {
                        throw new Error(`Signing failed with error code: ${result}`);
                    }
                    const signatureDataPtr = this.readUint32(signaturePtr + 4);
                    const signatureSize = this.readUint32(signaturePtr + 8);
                    const signature = copyHeapBytes(mod, signatureDataPtr, signatureSize);
                    mod.ccall('bitcoin_pqc_signature_free', 'void', ['number'], [signaturePtr]);
                    return {
                        bytes: signature,
                        size: signatureSize,
                    };
                }
                finally {
                    mod._free(signaturePtr);
                }
            }
            finally {
                mod._free(messagePtr);
            }
        }
        finally {
            zeroAndFree(mod, secretKeyPtr, secretKey.length);
        }
    }
    /**
     * Verify a signature
     * @param publicKey The public key
     * @param message The original message
     * @param signature The signature to verify
     * @param algorithm The algorithm to use
     */
    verify(publicKey, message, signature, algorithm) {
        this.ensureInitialized();
        assertValidAlgorithm(algorithm);
        assertUint8Array(publicKey, 'Public key');
        assertUint8Array(message, 'Message');
        if (!signature || !(signature.bytes instanceof Uint8Array)) {
            throw new Error('Signature bytes must be a Uint8Array');
        }
        const mod = this.module;
        if (algorithm === Algorithm.SECP256K1_SCHNORR && message.length !== MIN_SECP_MESSAGE_LENGTH) {
            throw new Error(EXACT_32_MESSAGE);
        }
        const publicKeyPtr = mallocOrThrow(mod, publicKey.length);
        try {
            heapU8(mod).set(publicKey, publicKeyPtr);
            const messagePtr = mallocOrThrow(mod, message.length);
            try {
                heapU8(mod).set(message, messagePtr);
                const signaturePtr = mallocOrThrow(mod, signature.bytes.length);
                try {
                    heapU8(mod).set(signature.bytes, signaturePtr);
                    const result = mod.ccall('bitcoin_pqc_verify', 'number', ['number', 'number', 'number', 'number', 'number', 'number', 'number'], [algorithm, publicKeyPtr, publicKey.length, messagePtr, message.length, signaturePtr, signature.bytes.length]);
                    return result === 0; // BITCOIN_PQC_OK = 0
                }
                finally {
                    mod._free(signaturePtr);
                }
            }
            finally {
                mod._free(messagePtr);
            }
        }
        finally {
            mod._free(publicKeyPtr);
        }
    }
    /**
     * Read a 32-bit unsigned integer from WASM memory
     */
    readUint32(ptr) {
        const mod = this.module;
        if (mod.HEAP32) {
            return (mod.HEAP32[ptr >> 2] >>> 0);
        }
        const heap = heapU8(mod);
        return ((heap[ptr] & 0xff) |
            ((heap[ptr + 1] & 0xff) << 8) |
            ((heap[ptr + 2] & 0xff) << 16) |
            ((heap[ptr + 3] & 0xff) << 24)) >>> 0;
    }
    /**
     * Get the underlying WASM module (for advanced usage)
     */
    getModule() {
        this.ensureInitialized();
        return this.module;
    }
}
// Export a singleton instance
export const bitcoinpqc = new BitcoinPQC();
// Export default
export default bitcoinpqc;
