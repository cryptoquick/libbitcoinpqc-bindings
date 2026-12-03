
# p2mr test vectors

This rust project contains the test vectors for BIP 360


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

P2MR construction waits on the separately maintained rust-bitcoin fork. The workshop sources still call `bitcoin::p2mr`. Stock crates.io bitcoin does not provide `p2mr` and is not used here as a stand-in.


