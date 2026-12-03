
# p2mr test vectors

This rust project contains the test vectors for BIP-360


## Run Test Vectors

These test vectors are being developed in conjunction with forks of [rust-bitcoin](https://github.com/jbride/rust-bitcoin/tree/p2mr) and [rust-miniscript](https://github.com/jbride/rust-miniscript/tree/p2mr-pqc) customized with p2mr functionality.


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

## Where `bitcoin::p2mr` comes from

The workshop still calls `bitcoin::p2mr`. That module still comes from the modified rust-bitcoin at https://github.com/cryptoquick/rust-bitcoin. The Operator is updating that fork. Stock crates.io bitcoin does not provide `p2mr`.


