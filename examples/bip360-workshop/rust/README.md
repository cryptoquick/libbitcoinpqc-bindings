# p2mr test vectors

This rust project contains the test vectors for BIP 360.

## Where `bitcoin::p2mr` comes from

Workshop sources still call `bitcoin::p2mr`. Those call sites stay unwired. The Operator maintains [cryptoquick/rust-bitcoin](https://github.com/cryptoquick/rust-bitcoin) separately. This tree does not add a git dependency on that fork. Stock crates.io bitcoin does not provide `p2mr` and is not used here as a stand-in.

## Run Test Vectors

1. environment variables
   ```
   // Specify Bitcoin network used when generating bip350 (bech32m) address
   // Options: regtest, testnet, signet
   // Default: mainnet
   $ export BITCOIN_NETWORK=<regtest | testnet | signet >
   ```

1. run a specific test:
   ```
   $ cargo test test_p2mr_single_leaf_script_tree -- --nocapture
   ```
