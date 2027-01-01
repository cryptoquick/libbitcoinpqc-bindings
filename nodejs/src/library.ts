export interface BitcoinPqcNative {
  bitcoin_pqc_public_key_size(algorithm: number): number;
  bitcoin_pqc_secret_key_size(algorithm: number): number;
  bitcoin_pqc_signature_size(algorithm: number): number;

  bitcoin_pqc_keygen(
    algorithm: number,
    randomData: Uint8Array
  ): { publicKey: Uint8Array; secretKey: Uint8Array; resultCode: number };

  bitcoin_pqc_sign(
    algorithm: number,
    secretKey: Uint8Array,
    message: Uint8Array
  ): { signature: Uint8Array; resultCode: number };

  bitcoin_pqc_verify(
    algorithm: number,
    publicKey: Uint8Array,
    message: Uint8Array,
    signature: Uint8Array
  ): number;
}

let nativeAddon: BitcoinPqcNative | null = null;
let loadError: unknown = null;

try {
  nativeAddon = require("../build/Release/bitcoinpqc");
} catch (error) {
  loadError = error;
}

function missingAddonError(): Error {
  const reason =
    loadError instanceof Error
      ? loadError.message
      : loadError
        ? String(loadError)
        : "native addon module is missing";
  return new Error(
    `Failed to load native bitcoinpqc addon (mock crypto is not available): ${reason}`
  );
}

export function getLibrary(): BitcoinPqcNative {
  if (!nativeAddon) {
    throw missingAddonError();
  }
  return nativeAddon;
}
