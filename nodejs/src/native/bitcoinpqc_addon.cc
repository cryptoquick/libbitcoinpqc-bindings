#include <cstring>
#include <napi.h>
#include <libbitcoinpqc/bitcoinpqc.h>

static bool ParseAlgorithm(const Napi::Env& env, const Napi::Value& value, int* algorithm) {
  if (!value.IsNumber()) {
    Napi::TypeError::New(env, "Number expected").ThrowAsJavaScriptException();
    return false;
  }

  double raw = value.As<Napi::Number>().DoubleValue();
  if (raw != 0.0 && raw != 1.0 && raw != 2.0) {
    Napi::Error::New(env, "Algorithm must be an integer in {0, 1, 2}")
        .ThrowAsJavaScriptException();
    return false;
  }

  *algorithm = static_cast<int>(raw);
  return true;
}

Napi::Value GetPublicKeySize(const Napi::CallbackInfo& info) {
  Napi::Env env = info.Env();

  if (info.Length() < 1) {
    Napi::TypeError::New(env, "Number expected").ThrowAsJavaScriptException();
    return env.Null();
  }

  int algorithm;
  if (!ParseAlgorithm(env, info[0], &algorithm)) {
    return env.Null();
  }
  size_t size = bitcoin_pqc_public_key_size(static_cast<bitcoin_pqc_algorithm_t>(algorithm));

  return Napi::Number::New(env, static_cast<double>(size));
}

Napi::Value GetSecretKeySize(const Napi::CallbackInfo& info) {
  Napi::Env env = info.Env();

  if (info.Length() < 1) {
    Napi::TypeError::New(env, "Number expected").ThrowAsJavaScriptException();
    return env.Null();
  }

  int algorithm;
  if (!ParseAlgorithm(env, info[0], &algorithm)) {
    return env.Null();
  }
  size_t size = bitcoin_pqc_secret_key_size(static_cast<bitcoin_pqc_algorithm_t>(algorithm));

  return Napi::Number::New(env, static_cast<double>(size));
}

Napi::Value GetSignatureSize(const Napi::CallbackInfo& info) {
  Napi::Env env = info.Env();

  if (info.Length() < 1) {
    Napi::TypeError::New(env, "Number expected").ThrowAsJavaScriptException();
    return env.Null();
  }

  int algorithm;
  if (!ParseAlgorithm(env, info[0], &algorithm)) {
    return env.Null();
  }
  size_t size = bitcoin_pqc_signature_size(static_cast<bitcoin_pqc_algorithm_t>(algorithm));

  return Napi::Number::New(env, static_cast<double>(size));
}

/**
 * Generate a key pair
 */
Napi::Value GenerateKeypair(const Napi::CallbackInfo& info) {
  Napi::Env env = info.Env();

  if (info.Length() < 2 || !info[1].IsTypedArray()) {
    Napi::TypeError::New(env, "Wrong arguments").ThrowAsJavaScriptException();
    return env.Null();
  }

  int algorithm;
  if (!ParseAlgorithm(env, info[0], &algorithm)) {
    return env.Null();
  }
  Napi::Uint8Array randomData = info[1].As<Napi::Uint8Array>();

  size_t min_entropy = 128;
  if (algorithm == BITCOIN_PQC_SECP256K1_SCHNORR) {
    min_entropy = 32;
  }

  if (randomData.ByteLength() < min_entropy) {
    Napi::Error::New(env, "Random data is too short for the selected algorithm")
        .ThrowAsJavaScriptException();
    return env.Null();
  }

  // Set up keypair struct
  bitcoin_pqc_keypair_t keypair;
  bitcoin_pqc_error_t result = bitcoin_pqc_keygen(
    static_cast<bitcoin_pqc_algorithm_t>(algorithm),
    &keypair,
    randomData.Data(),
    randomData.ByteLength()
  );

  // Create result object
  Napi::Object returnValue = Napi::Object::New(env);

  // Check for errors
  if (result != BITCOIN_PQC_OK) {
    returnValue.Set("resultCode", Napi::Number::New(env, static_cast<double>(result)));
    returnValue.Set("publicKey", Napi::Uint8Array::New(env, 0));
    returnValue.Set("secretKey", Napi::Uint8Array::New(env, 0));
    return returnValue;
  }

  // Copy public key
  Napi::Uint8Array publicKey = Napi::Uint8Array::New(env, keypair.public_key_size);
  memcpy(publicKey.Data(), keypair.public_key, keypair.public_key_size);
  returnValue.Set("publicKey", publicKey);

  // Copy secret key
  Napi::Uint8Array secretKey = Napi::Uint8Array::New(env, keypair.secret_key_size);
  memcpy(secretKey.Data(), keypair.secret_key, keypair.secret_key_size);
  returnValue.Set("secretKey", secretKey);

  // Set result code
  returnValue.Set("resultCode", Napi::Number::New(env, 0)); // BITCOIN_PQC_OK

  // Clean up
  bitcoin_pqc_keypair_free(&keypair);

  return returnValue;
}

/**
 * Sign a message
 */
Napi::Value SignMessage(const Napi::CallbackInfo& info) {
  Napi::Env env = info.Env();

  if (info.Length() < 3 || !info[1].IsTypedArray() || !info[2].IsTypedArray()) {
    Napi::TypeError::New(env, "Wrong arguments").ThrowAsJavaScriptException();
    return env.Null();
  }

  int algorithm;
  if (!ParseAlgorithm(env, info[0], &algorithm)) {
    return env.Null();
  }
  Napi::Uint8Array secretKey = info[1].As<Napi::Uint8Array>();
  Napi::Uint8Array message = info[2].As<Napi::Uint8Array>();

  // Set up signature struct
  bitcoin_pqc_signature_t signature;
  bitcoin_pqc_error_t result = bitcoin_pqc_sign(
    static_cast<bitcoin_pqc_algorithm_t>(algorithm),
    secretKey.Data(),
    secretKey.ByteLength(),
    message.Data(),
    message.ByteLength(),
    &signature
  );

  // Create result object
  Napi::Object returnValue = Napi::Object::New(env);

  // Check for errors
  if (result != BITCOIN_PQC_OK) {
    returnValue.Set("resultCode", Napi::Number::New(env, static_cast<double>(result)));
    returnValue.Set("signature", Napi::Uint8Array::New(env, 0));
    return returnValue;
  }

  // Copy signature
  Napi::Uint8Array signatureData = Napi::Uint8Array::New(env, signature.signature_size);
  memcpy(signatureData.Data(), signature.signature, signature.signature_size);
  returnValue.Set("signature", signatureData);

  // Set result code
  returnValue.Set("resultCode", Napi::Number::New(env, 0)); // BITCOIN_PQC_OK

  // Clean up
  bitcoin_pqc_signature_free(&signature);

  return returnValue;
}

/**
 * Verify a signature
 */
Napi::Value VerifySignature(const Napi::CallbackInfo& info) {
  Napi::Env env = info.Env();

  if (info.Length() < 4 || !info[1].IsTypedArray() ||
      !info[2].IsTypedArray() || !info[3].IsTypedArray()) {
    Napi::TypeError::New(env, "Wrong arguments").ThrowAsJavaScriptException();
    return env.Null();
  }

  int algorithm;
  if (!ParseAlgorithm(env, info[0], &algorithm)) {
    return env.Null();
  }
  Napi::Uint8Array publicKey = info[1].As<Napi::Uint8Array>();
  Napi::Uint8Array message = info[2].As<Napi::Uint8Array>();
  Napi::Uint8Array signature = info[3].As<Napi::Uint8Array>();

  // Verify signature
  bitcoin_pqc_error_t result = bitcoin_pqc_verify(
    static_cast<bitcoin_pqc_algorithm_t>(algorithm),
    publicKey.Data(),
    publicKey.ByteLength(),
    message.Data(),
    message.ByteLength(),
    signature.Data(),
    signature.ByteLength()
  );

  // Return result code
  return Napi::Number::New(env, static_cast<double>(result));
}

/**
 * Initialize the module
 */
Napi::Object Init(Napi::Env env, Napi::Object exports) {
  exports.Set("bitcoin_pqc_public_key_size", Napi::Function::New(env, GetPublicKeySize));
  exports.Set("bitcoin_pqc_secret_key_size", Napi::Function::New(env, GetSecretKeySize));
  exports.Set("bitcoin_pqc_signature_size", Napi::Function::New(env, GetSignatureSize));
  exports.Set("bitcoin_pqc_keygen", Napi::Function::New(env, GenerateKeypair));
  exports.Set("bitcoin_pqc_sign", Napi::Function::New(env, SignMessage));
  exports.Set("bitcoin_pqc_verify", Napi::Function::New(env, VerifySignature));
  return exports;
}

NODE_API_MODULE(bitcoinpqc, Init)
