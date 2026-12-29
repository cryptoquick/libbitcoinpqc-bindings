//! P2MR script-path spend harness sized to `p2mr_spending.json`.
//! Not a general Bitcoin VM. Not a shipping crate.
//!
//! Parse uses `Deserializer::disable_recursion_limit` because the depth-128
//! tree nests past serde_json's default 128.

use bitcoinpqc::{verify, Algorithm, PublicKey, Signature as PqcSignature};
use secp256k1::schnorr::sign_with_aux_rand;
use secp256k1::Keypair;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/vectors/p2mr/fixtures")
}

fn spending_path() -> PathBuf {
    fixtures_dir().join("p2mr_spending.json")
}

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().into()
}

fn tagged_hash(tag: &str, data: &[u8]) -> [u8; 32] {
    let tag_hash = sha256(tag.as_bytes());
    let mut buf = Vec::with_capacity(64 + data.len());
    buf.extend_from_slice(&tag_hash);
    buf.extend_from_slice(&tag_hash);
    buf.extend_from_slice(data);
    sha256(&buf)
}

fn h2b(h: &str) -> Vec<u8> {
    hex::decode(h).expect("valid hex")
}

fn serialize_varbytes(b: &[u8]) -> Vec<u8> {
    let n = b.len() as u64;
    let mut out = Vec::new();
    if n < 0xfd {
        out.push(n as u8);
    } else if n <= 0xffff {
        out.push(0xfd);
        out.extend_from_slice(&(n as u16).to_le_bytes());
    } else if n <= 0xffff_ffff {
        out.push(0xfe);
        out.extend_from_slice(&(n as u32).to_le_bytes());
    } else {
        out.push(0xff);
        out.extend_from_slice(&n.to_le_bytes());
    }
    out.extend_from_slice(b);
    out
}

fn tapleaf_hash(script: &[u8], tapleaf_ver: u8) -> [u8; 32] {
    let mut data = vec![tapleaf_ver & 0xfe];
    data.extend_from_slice(&serialize_varbytes(script));
    tagged_hash("TapLeaf", &data)
}

fn tapbranch_hash(left: &[u8; 32], right: &[u8; 32]) -> [u8; 32] {
    let (a, b) = if left <= right {
        (left.as_slice(), right.as_slice())
    } else {
        (right.as_slice(), left.as_slice())
    };
    let mut data = Vec::with_capacity(64);
    data.extend_from_slice(a);
    data.extend_from_slice(b);
    tagged_hash("TapBranch", &data)
}

fn leaf_version(leaf: &Value) -> u8 {
    leaf.get("leafVersion")
        .and_then(|v| v.as_u64())
        .unwrap_or(0xc0) as u8
}

fn leaf_script_bytes(leaf: &Value) -> Vec<u8> {
    let script = leaf
        .get("script")
        .and_then(|v| v.as_str())
        .expect("leaf script");
    h2b(script)
}

fn compute_merkle_root(tree: &Value) -> [u8; 32] {
    if tree.is_object() {
        return tapleaf_hash(&leaf_script_bytes(tree), leaf_version(tree));
    }
    let arr = tree.as_array().expect("branch is array");
    assert_eq!(arr.len(), 2, "branch must have two children");
    let left = compute_merkle_root(&arr[0]);
    let right = compute_merkle_root(&arr[1]);
    tapbranch_hash(&left, &right)
}

/// Path encoding matches `p2mr_construction.rs` / python `walk_script_tree_paths`.
/// u128 because the spending fixture includes a depth-128 left spine.
fn leaf_path_for_id(tree: &Value, target: u64) -> u128 {
    fn walk(tree: &Value, target: u64, path: u128, depth: u32) -> Option<u128> {
        if tree.is_object() {
            let id = tree.get("id").and_then(|v| v.as_u64());
            return if id == Some(target) { Some(path) } else { None };
        }
        let arr = tree.as_array().expect("branch");
        assert_eq!(arr.len(), 2);
        walk(&arr[0], target, path, depth + 1)
            .or_else(|| walk(&arr[1], target, path | (1u128 << depth), depth + 1))
    }
    walk(tree, target, 0, 0).unwrap_or_else(|| panic!("leafId {target} not in tree"))
}

fn compute_control_block(path: u128, tree: &Value) -> Vec<u8> {
    fn walk(path: u128, node: &Value) -> (u8, Vec<u8>) {
        if node.is_object() {
            return (leaf_version(node) | 1, Vec::new());
        }
        let arr = node.as_array().expect("branch");
        assert_eq!(arr.len(), 2);
        let bit = (path & 1) as usize;
        let sibling = &arr[bit ^ 1];
        let child = &arr[bit];
        let sib_root = compute_merkle_root(sibling);
        let (ver, deeper) = walk(path >> 1, child);
        let mut out = deeper;
        out.extend_from_slice(&sib_root);
        (ver, out)
    }
    let (ver, siblings) = walk(path, tree);
    let mut out = vec![ver];
    out.extend(siblings);
    out
}

fn load_json_unbounded(path: &std::path::Path) -> Value {
    let raw = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
    let mut de = serde_json::Deserializer::from_str(&raw);
    de.disable_recursion_limit();
    Value::deserialize(&mut de).unwrap_or_else(|e| panic!("json {path:?}: {e}"))
}

const SIGHASH_DEFAULT: u8 = 0x00;
const SIGHASH_NONE: u8 = 0x02;
const SIGHASH_SINGLE: u8 = 0x03;
const SIGHASH_ANYONECANPAY: u8 = 0x80;
const TAPLEAF_TAPSCRIPT: u8 = 0xc0;
const MAX_CONTROL_DEPTH: usize = 128;

fn is_defined_hash_type(ht: u8) -> bool {
    matches!(ht, 0x00..=0x03 | 0x81..=0x83)
}

struct TxIn {
    txid: [u8; 32],
    vout: u32,
    #[allow(dead_code)]
    script_sig: Vec<u8>,
    sequence: u32,
    witness: Vec<Vec<u8>>,
}

struct TxOut {
    amount: u64,
    script_pubkey: Vec<u8>,
}

struct Tx {
    version: i32,
    inputs: Vec<TxIn>,
    outputs: Vec<TxOut>,
    locktime: u32,
}

struct Cursor<'a> {
    data: &'a [u8],
    i: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, i: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.i)
    }

    fn read(&mut self, n: usize) -> &'a [u8] {
        assert!(
            self.remaining() >= n,
            "tx parse: need {n} bytes, have {}",
            self.remaining()
        );
        let s = &self.data[self.i..self.i + n];
        self.i += n;
        s
    }

    fn read_u8(&mut self) -> u8 {
        self.read(1)[0]
    }

    fn read_u32(&mut self) -> u32 {
        let mut b = [0u8; 4];
        b.copy_from_slice(self.read(4));
        u32::from_le_bytes(b)
    }

    fn read_i32(&mut self) -> i32 {
        let mut b = [0u8; 4];
        b.copy_from_slice(self.read(4));
        i32::from_le_bytes(b)
    }

    fn read_u64(&mut self) -> u64 {
        let mut b = [0u8; 8];
        b.copy_from_slice(self.read(8));
        u64::from_le_bytes(b)
    }

    fn read_compact_size(&mut self) -> u64 {
        let first = self.read_u8();
        match first {
            n if n < 0xfd => n as u64,
            0xfd => {
                let mut b = [0u8; 2];
                b.copy_from_slice(self.read(2));
                u16::from_le_bytes(b) as u64
            }
            0xfe => self.read_u32() as u64,
            0xff => self.read_u64(),
            _ => unreachable!(),
        }
    }

    fn read_varbytes(&mut self) -> Vec<u8> {
        let n = self.read_compact_size() as usize;
        self.read(n).to_vec()
    }
}

fn parse_tx(raw: &[u8]) -> Tx {
    let mut c = Cursor::new(raw);
    let version = c.read_i32();
    let mut peek = Cursor {
        data: c.data,
        i: c.i,
    };
    let marker = if peek.remaining() >= 2 {
        peek.read(2).to_vec()
    } else {
        vec![]
    };
    let segwit = marker == [0x00, 0x01];
    if segwit {
        let _ = c.read(2);
    }
    let n_in = c.read_compact_size() as usize;
    let mut inputs = Vec::with_capacity(n_in);
    for _ in 0..n_in {
        let mut txid = [0u8; 32];
        txid.copy_from_slice(c.read(32));
        let vout = c.read_u32();
        let script_sig = c.read_varbytes();
        let sequence = c.read_u32();
        inputs.push(TxIn {
            txid,
            vout,
            script_sig,
            sequence,
            witness: Vec::new(),
        });
    }
    let n_out = c.read_compact_size() as usize;
    let mut outputs = Vec::with_capacity(n_out);
    for _ in 0..n_out {
        let amount = c.read_u64();
        let script_pubkey = c.read_varbytes();
        outputs.push(TxOut {
            amount,
            script_pubkey,
        });
    }
    if segwit {
        for inp in inputs.iter_mut() {
            let n_stack = c.read_compact_size() as usize;
            let mut w = Vec::with_capacity(n_stack);
            for _ in 0..n_stack {
                w.push(c.read_varbytes());
            }
            inp.witness = w;
        }
    }
    let locktime = c.read_u32();
    assert_eq!(c.remaining(), 0, "tx parse: trailing bytes");
    Tx {
        version,
        inputs,
        outputs,
        locktime,
    }
}

struct Utxo {
    script_pubkey: Vec<u8>,
    amount: u64,
}

fn utxo_from_json(v: &Value) -> Utxo {
    Utxo {
        script_pubkey: h2b(v["scriptPubKey"].as_str().expect("scriptPubKey")),
        amount: v["amountSats"].as_u64().expect("amountSats"),
    }
}

fn serialize_outpoint(inp: &TxIn) -> Vec<u8> {
    let mut v = Vec::with_capacity(36);
    v.extend_from_slice(&inp.txid);
    v.extend_from_slice(&inp.vout.to_le_bytes());
    v
}

fn serialize_txout(out: &TxOut) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&out.amount.to_le_bytes());
    v.extend_from_slice(&serialize_varbytes(&out.script_pubkey));
    v
}

struct SharedHashes {
    hash_prevouts: [u8; 32],
    hash_amounts: [u8; 32],
    hash_scriptpubkeys: [u8; 32],
    hash_sequences: [u8; 32],
    hash_outputs: [u8; 32],
}

fn shared_hashes(tx: &Tx, utxos: &[Utxo]) -> SharedHashes {
    assert_eq!(tx.inputs.len(), utxos.len());
    let mut prevouts = Vec::new();
    let mut amounts = Vec::new();
    let mut spks = Vec::new();
    let mut seqs = Vec::new();
    for (inp, u) in tx.inputs.iter().zip(utxos.iter()) {
        prevouts.extend_from_slice(&serialize_outpoint(inp));
        amounts.extend_from_slice(&u.amount.to_le_bytes());
        spks.extend_from_slice(&serialize_varbytes(&u.script_pubkey));
        seqs.extend_from_slice(&inp.sequence.to_le_bytes());
    }
    let mut outs = Vec::new();
    for o in &tx.outputs {
        outs.extend_from_slice(&serialize_txout(o));
    }
    SharedHashes {
        hash_prevouts: sha256(&prevouts),
        hash_amounts: sha256(&amounts),
        hash_scriptpubkeys: sha256(&spks),
        hash_sequences: sha256(&seqs),
        hash_outputs: sha256(&outs),
    }
}

/// BIP 341 script-path SigMsg including epoch 0x00, then TapSighash.
/// Returns (sigMsg including epoch, sigHash).
fn tap_sighash(
    tx: &Tx,
    utxos: &[Utxo],
    input_index: usize,
    hash_type: u8,
    annex: Option<&[u8]>,
    tapleaf: &[u8; 32],
    hashes: &SharedHashes,
) -> (Vec<u8>, [u8; 32]) {
    let anyonecanpay = (hash_type & SIGHASH_ANYONECANPAY) != 0;
    let base = hash_type & 3;
    let mut msg = vec![0x00, hash_type];
    msg.extend_from_slice(&tx.version.to_le_bytes());
    msg.extend_from_slice(&tx.locktime.to_le_bytes());
    if !anyonecanpay {
        msg.extend_from_slice(&hashes.hash_prevouts);
        msg.extend_from_slice(&hashes.hash_amounts);
        msg.extend_from_slice(&hashes.hash_scriptpubkeys);
        msg.extend_from_slice(&hashes.hash_sequences);
    }
    if base != SIGHASH_NONE && base != SIGHASH_SINGLE {
        msg.extend_from_slice(&hashes.hash_outputs);
    }
    let spend_type = (1u8 << 1) | u8::from(annex.is_some());
    msg.push(spend_type);
    if anyonecanpay {
        let inp = &tx.inputs[input_index];
        let u = &utxos[input_index];
        msg.extend_from_slice(&serialize_outpoint(inp));
        msg.extend_from_slice(&u.amount.to_le_bytes());
        msg.extend_from_slice(&serialize_varbytes(&u.script_pubkey));
        msg.extend_from_slice(&inp.sequence.to_le_bytes());
    } else {
        msg.extend_from_slice(&(input_index as u32).to_le_bytes());
    }
    if let Some(ann) = annex {
        msg.extend_from_slice(&sha256(&serialize_varbytes(ann)));
    }
    if base == SIGHASH_SINGLE {
        if input_index < tx.outputs.len() {
            msg.extend_from_slice(&sha256(&serialize_txout(&tx.outputs[input_index])));
        } else {
            msg.extend_from_slice(&[0u8; 32]);
        }
    }
    msg.extend_from_slice(tapleaf);
    msg.push(0x00);
    msg.extend_from_slice(&0xffff_ffffu32.to_le_bytes());
    let sighash = tagged_hash("TapSighash", &msg);
    (msg, sighash)
}

fn sign_bip340_zero_aux(seckey: &[u8], sighash: &[u8; 32]) -> [u8; 64] {
    let mut sk = [0u8; 32];
    sk.copy_from_slice(seckey);
    let keypair = Keypair::from_secret_bytes(sk).expect("secp256k1 secret");
    let sig = sign_with_aux_rand(sighash, &keypair, &[0u8; 32]);
    sig.to_byte_array()
}

fn p2mr_program(spk: &[u8]) -> Option<[u8; 32]> {
    if spk.len() == 34 && spk[0] == 0x52 && spk[1] == 0x20 {
        let mut p = [0u8; 32];
        p.copy_from_slice(&spk[2..]);
        Some(p)
    } else {
        None
    }
}

fn merkle_from_control(script: &[u8], control: &[u8]) -> [u8; 32] {
    let leaf_ver = control[0] & 0xfe;
    let mut k = tapleaf_hash(script, leaf_ver);
    for chunk in control[1..].chunks(32) {
        let mut sib = [0u8; 32];
        sib.copy_from_slice(chunk);
        k = tapbranch_hash(&k, &sib);
    }
    k
}

fn parse_schnorr_sig(sig: &[u8]) -> Result<(&[u8], u8), &'static str> {
    match sig.len() {
        64 => Ok((sig, SIGHASH_DEFAULT)),
        65 => {
            let ht = sig[64];
            // BIP 341: a 65-byte signature must not use hash type 0x00.
            if ht == SIGHASH_DEFAULT || !is_defined_hash_type(ht) {
                return Err("invalid hash type");
            }
            Ok((&sig[..64], ht))
        }
        _ => Err("invalid signature"),
    }
}

fn verify_bip340(xonly: &[u8], sighash: &[u8; 32], sig64: &[u8]) -> Result<(), &'static str> {
    let pk = PublicKey::try_from_slice(Algorithm::SECP256K1_SCHNORR, xonly)
        .map_err(|_| "invalid signature")?;
    let sig = PqcSignature::try_from_slice(Algorithm::SECP256K1_SCHNORR, sig64)
        .map_err(|_| "invalid signature")?;
    verify(&pk, sighash, &sig).map_err(|_| "invalid signature")
}

fn execute_leaf(
    script: &[u8],
    stack: &[Vec<u8>],
    tx: &Tx,
    utxos: &[Utxo],
    input_index: usize,
    annex: Option<&[u8]>,
    tapleaf: &[u8; 32],
    hashes: &SharedHashes,
) -> Result<(), &'static str> {
    if script == [0x51] {
        if stack.is_empty() {
            return Ok(());
        }
        return Err("invalid signature");
    }
    if script == [0x6a] {
        return Err("invalid signature");
    }
    if script.len() == 34 && script[0] == 0x20 && script[33] == 0xac {
        if stack.is_empty() {
            return Err("missing signature");
        }
        if stack.len() != 1 {
            return Err("invalid signature");
        }
        let (sig64, ht) = parse_schnorr_sig(&stack[0])?;
        // BIP 341: SIGHASH_SINGLE without an output at the same index is invalid.
        if (ht & 3) == SIGHASH_SINGLE && input_index >= tx.outputs.len() {
            return Err("invalid hash type");
        }
        let (_msg, sighash) = tap_sighash(tx, utxos, input_index, ht, annex, tapleaf, hashes);
        return verify_bip340(&script[1..33], &sighash, sig64);
    }
    panic!(
        "unhandled leaf script {}; extend the executor",
        hex::encode(script)
    );
}

/// BIP 341: SIGHASH_SINGLE (with or without ANYONECANPAY) is invalid when the
/// spent input has no output at the same index. Each signed SIGHASH_SINGLE input
/// of the fixture is re-signed over the message that carries 32 zero bytes in
/// place of sha_single_output, so the signature itself verifies; with the
/// outputs from its index onwards removed, the spend must still be rejected.
#[test]
fn p2mr_spending_single_without_matching_output_rejected() {
    let data = load_spending();
    let groups = data["scriptPathSpending"]
        .as_array()
        .expect("scriptPathSpending");
    let mut seen = Vec::new();
    for group in groups {
        let tx_hex = group["auxiliary"]["fullySignedTx"]
            .as_str()
            .expect("fullySignedTx");
        let utxos: Vec<Utxo> = group["given"]["utxosSpent"]
            .as_array()
            .expect("utxosSpent")
            .iter()
            .map(utxo_from_json)
            .collect();
        for spend in group["inputSpending"].as_array().expect("inputSpending") {
            let given = &spend["given"];
            let Some(ht) = given["hashType"].as_u64() else {
                continue;
            };
            let ht = ht as u8;
            if (ht & 3) != SIGHASH_SINGLE || given["privkey"].is_null() {
                continue;
            }
            let comment = spend["comment"].as_str().unwrap_or("?");
            let idx = given["txinIndex"].as_u64().expect("txinIndex") as usize;
            let mut tx = parse_tx(&h2b(tx_hex));
            assert_eq!(validate_spend(&tx, &utxos, idx), Ok(()), "{comment}");
            assert_eq!(
                tx.inputs[idx].witness.len(),
                3,
                "{comment}: expected [sig, script, control]"
            );
            tx.outputs.truncate(idx);
            let script = tx.inputs[idx].witness[1].clone();
            let tapleaf = tapleaf_hash(&script, tx.inputs[idx].witness[2][0] & 0xfe);
            let hashes = shared_hashes(&tx, &utxos);
            let (_msg, sighash) = tap_sighash(&tx, &utxos, idx, ht, None, &tapleaf, &hashes);
            let privkey = h2b(given["privkey"].as_str().unwrap());
            let mut sig = sign_bip340_zero_aux(&privkey, &sighash).to_vec();
            assert_eq!(
                verify_bip340(&script[1..33], &sighash, &sig),
                Ok(()),
                "{comment}"
            );
            sig.push(ht);
            tx.inputs[idx].witness[0] = sig;
            assert_eq!(
                validate_spend(&tx, &utxos, idx),
                Err("invalid hash type"),
                "{comment}: SIGHASH_SINGLE without a matching output must be rejected"
            );
            seen.push(ht);
        }
    }
    for ht in [SIGHASH_SINGLE, SIGHASH_SINGLE | SIGHASH_ANYONECANPAY] {
        assert!(
            seen.contains(&ht),
            "no signed input with hash type {ht:#04x} found"
        );
    }
}

/// Script-path validator for one spent input. Error strings are contracts.
fn validate_spend(tx: &Tx, utxos: &[Utxo], input_index: usize) -> Result<(), &'static str> {
    assert_eq!(tx.inputs.len(), utxos.len());
    let witness = &tx.inputs[input_index].witness;
    if witness.is_empty() {
        return Err("empty witness");
    }
    let mut stack = witness.clone();
    let mut annex = None;
    if stack.last().and_then(|e| e.first()).copied() == Some(0x50) {
        if stack.len() < 3 {
            return Err("annex with fewer than two remaining witness elements");
        }
        annex = stack.pop();
    }
    if stack.len() < 2 {
        return Err("fewer than two witness elements");
    }
    let control = stack.pop().unwrap();
    let script = stack.pop().unwrap();
    let clen = control.len();
    if clen == 0 || (clen - 1) % 32 != 0 {
        return Err("invalid control block size");
    }
    let depth = (clen - 1) / 32;
    if depth > MAX_CONTROL_DEPTH {
        return Err("invalid control block size");
    }
    if (control[0] & 1) == 0 {
        return Err("invalid control byte");
    }
    let program =
        p2mr_program(&utxos[input_index].script_pubkey).ok_or("witness program mismatch")?;
    let root = merkle_from_control(&script, &control);
    if root != program {
        return Err("witness program mismatch");
    }
    let leaf_ver = control[0] & 0xfe;
    if leaf_ver != TAPLEAF_TAPSCRIPT {
        return Ok(());
    }
    let tapleaf = tapleaf_hash(&script, leaf_ver);
    let hashes = shared_hashes(tx, utxos);
    execute_leaf(
        &script,
        &stack,
        tx,
        utxos,
        input_index,
        annex.as_deref(),
        &tapleaf,
        &hashes,
    )
}

fn json_hex_list(v: &Value) -> Vec<String> {
    v.as_array()
        .expect("array")
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

fn trees_same_scripts(a: &Value, b: &Value) -> bool {
    if a.is_object() && b.is_object() {
        return leaf_script_bytes(a) == leaf_script_bytes(b) && leaf_version(a) == leaf_version(b);
    }
    match (a.as_array(), b.as_array()) {
        (Some(aa), Some(bb)) if aa.len() == bb.len() => aa
            .iter()
            .zip(bb.iter())
            .all(|(x, y)| trees_same_scripts(x, y)),
        _ => false,
    }
}

const VALID_COMMENT_PREFIXES: &[&str] = &[
    "two-leaf tree, depth-1 leaf, SIGHASH_DEFAULT",
    "three-leaf tree, depth-2 leaf, SIGHASH_ALL",
    "annex present: last witness element, covered by the signature",
    "depth-0 CHECKSIG leaf: Script executes and verifies a SIGHASH_DEFAULT signature",
    "p2mr_different_version_leaves through the 0xfa leaf: unknown leaf versions are unencumbered",
    "depth-128 leaf: the control block is exactly the maximum 1 + 32*128 bytes",
    "two-leaf tree, depth-1 leaf, SIGHASH_SINGLE",
    "three-leaf tree, depth-2 leaf, SIGHASH_SINGLE|ANYONECANPAY",
    "two-leaf tree, depth-1 leaf, SIGHASH_NONE",
    "three-leaf tree, depth-1 leaf, SIGHASH_NONE|ANYONECANPAY",
    "three-leaf tree, depth-2 leaf, SIGHASH_ALL|ANYONECANPAY",
    "unknown leaf version 0xfa at depth 1 whose script is OP_RETURN, so the spend is valid only if the script is not executed",
];

const INVALID_CONTRACTS: &[(&str, &str)] = &[
    ("p2mr_spend_invalid_signature", "invalid signature"),
    (
        "p2mr_spend_tampered_merkle_path",
        "witness program mismatch",
    ),
    (
        "p2mr_spend_control_byte_low_bit_zero",
        "invalid control byte",
    ),
    (
        "p2mr_spend_single_witness_element",
        "fewer than two witness elements",
    ),
    (
        "p2mr_spend_two_elements_ending_in_annex",
        "annex with fewer than two remaining witness elements",
    ),
    (
        "p2mr_spend_control_block_too_deep",
        "invalid control block size",
    ),
    ("p2mr_spend_empty_witness", "empty witness"),
    (
        "p2mr_spend_empty_control_block",
        "invalid control block size",
    ),
    (
        "p2mr_spend_control_block_bad_length",
        "invalid control block size",
    ),
    ("p2mr_spend_undefined_hash_type", "invalid hash type"),
    (
        "p2mr_spend_depth_zero_missing_signature",
        "missing signature",
    ),
];

#[test]
fn p2mr_spending_fixture_exists() {
    let path = spending_path();
    assert!(
        path.is_file(),
        "missing fixture {path:?}; expected tests/vectors/p2mr/fixtures/p2mr_spending.json"
    );
}

fn load_spending() -> Value {
    let path = spending_path();
    assert!(path.is_file(), "missing fixture {path:?}");
    load_json_unbounded(&path)
}

fn check_valid_input(group: &Value, spend: &Value, comment: &str) -> Result<(), String> {
    let tx_hex = group["given"]["rawUnsignedTx"]
        .as_str()
        .ok_or_else(|| format!("{comment}: missing rawUnsignedTx"))?;
    let mut tx = parse_tx(&h2b(tx_hex));
    let utxos: Vec<Utxo> = group["given"]["utxosSpent"]
        .as_array()
        .ok_or_else(|| format!("{comment}: missing utxosSpent"))?
        .iter()
        .map(utxo_from_json)
        .collect();
    let hashes = shared_hashes(&tx, &utxos);
    let gi = &group["intermediary"];
    if hex::encode(hashes.hash_prevouts) != gi["hashPrevouts"].as_str().unwrap() {
        return Err(format!("{comment}: hashPrevouts mismatch"));
    }
    if hex::encode(hashes.hash_amounts) != gi["hashAmounts"].as_str().unwrap() {
        return Err(format!("{comment}: hashAmounts mismatch"));
    }
    if hex::encode(hashes.hash_scriptpubkeys) != gi["hashScriptPubkeys"].as_str().unwrap() {
        return Err(format!("{comment}: hashScriptPubkeys mismatch"));
    }
    if hex::encode(hashes.hash_sequences) != gi["hashSequences"].as_str().unwrap() {
        return Err(format!("{comment}: hashSequences mismatch"));
    }
    if hex::encode(hashes.hash_outputs) != gi["hashOutputs"].as_str().unwrap() {
        return Err(format!("{comment}: hashOutputs mismatch"));
    }

    let given = &spend["given"];
    let inter = &spend["intermediary"];
    let expected = &spend["expected"];
    let tree = &given["scriptTree"];
    let leaf_id = given["leafId"]
        .as_u64()
        .ok_or_else(|| format!("{comment}: leafId"))?;
    let idx = given["txinIndex"]
        .as_u64()
        .ok_or_else(|| format!("{comment}: txinIndex"))? as usize;
    let path = leaf_path_for_id(tree, leaf_id);
    let leaf = {
        fn find<'a>(tree: &'a Value, id: u64) -> Option<&'a Value> {
            if tree.is_object() {
                return if tree.get("id").and_then(|v| v.as_u64()) == Some(id) {
                    Some(tree)
                } else {
                    None
                };
            }
            tree.as_array()?.iter().find_map(|c| find(c, id))
        }
        find(tree, leaf_id).ok_or_else(|| format!("{comment}: leaf not found"))?
    };
    let leaf_h = tapleaf_hash(&leaf_script_bytes(leaf), leaf_version(leaf));
    let merkle = compute_merkle_root(tree);
    let control = compute_control_block(path, tree);
    if hex::encode(leaf_h) != inter["leafHash"].as_str().unwrap() {
        return Err(format!("{comment}: leafHash mismatch"));
    }
    if hex::encode(merkle) != inter["merkleRoot"].as_str().unwrap() {
        return Err(format!("{comment}: merkleRoot mismatch"));
    }
    if hex::encode(&control) != inter["controlBlock"].as_str().unwrap() {
        return Err(format!("{comment}: controlBlock mismatch"));
    }
    let exp_wit = json_hex_list(&expected["witness"]);
    if given["privkey"].is_null() {
        if !inter["sigMsg"].is_null() || !inter["sigHash"].is_null() {
            return Err(format!(
                "{comment}: unsigned spend must have null sigMsg/sigHash"
            ));
        }
    } else {
        let privkey = h2b(given["privkey"].as_str().unwrap());
        let ht = given["hashType"].as_u64().unwrap() as u8;
        let annex = given["annex"].as_str().map(h2b);
        let (sig_msg, sig_hash) =
            tap_sighash(&tx, &utxos, idx, ht, annex.as_deref(), &leaf_h, &hashes);
        if hex::encode(&sig_msg) != inter["sigMsg"].as_str().unwrap() {
            return Err(format!("{comment}: sigMsg mismatch"));
        }
        if hex::encode(sig_hash) != inter["sigHash"].as_str().unwrap() {
            return Err(format!("{comment}: sigHash mismatch"));
        }
        let mut wit0 = sign_bip340_zero_aux(&privkey, &sig_hash).to_vec();
        if ht != SIGHASH_DEFAULT {
            wit0.push(ht);
        }
        if hex::encode(&wit0) != exp_wit[0] {
            return Err(format!(
                "{comment}: reconstructed all-zero-aux signature mismatch expected.witness[0]"
            ));
        }
        let xonly = &leaf_script_bytes(leaf)[1..33];
        verify_bip340(xonly, &sig_hash, &wit0[..64])
            .map_err(|_| format!("{comment}: bitcoinpqc::verify failed on reconstructed sig"))?;
    }
    let derived_wit: Vec<String> = {
        let mut w = Vec::new();
        if !given["privkey"].is_null() {
            w.push(exp_wit[0].clone());
        }
        w.push(hex::encode(leaf_script_bytes(leaf)));
        w.push(hex::encode(&control));
        if let Some(a) = given["annex"].as_str() {
            w.push(a.to_string());
        }
        w
    };
    if derived_wit != exp_wit {
        return Err(format!(
            "{comment}: witness mismatch derived={derived_wit:?} expected={exp_wit:?}"
        ));
    }

    tx.inputs[idx].witness = exp_wit.iter().map(|h| h2b(h)).collect();
    validate_spend(&tx, &utxos, idx)
        .map_err(|e| format!("{comment}: validator rejected valid spend: {e}"))
}

#[test]
fn p2mr_spending_valid_inputs_accepted() {
    let data = load_spending();
    assert_eq!(data["version"], 1);
    let groups = data["scriptPathSpending"]
        .as_array()
        .expect("scriptPathSpending");
    let mut comments = Vec::new();
    let mut failures = Vec::new();
    for group in groups {
        let spends = group["inputSpending"].as_array().expect("inputSpending");
        for spend in spends {
            let comment = spend["comment"].as_str().unwrap_or("?").to_string();
            comments.push(comment.clone());
            if let Err(e) = check_valid_input(group, spend, &comment) {
                failures.push(e);
            }
        }
    }
    assert_eq!(
        comments.len(),
        12,
        "expected 12 valid scriptPathSpending inputs, got {}: {comments:?}",
        comments.len()
    );
    for prefix in VALID_COMMENT_PREFIXES {
        assert!(
            comments.iter().any(|c| c.starts_with(prefix)),
            "missing valid vector whose comment starts with {prefix:?}; have {comments:?}"
        );
    }
    assert!(
        failures.is_empty(),
        "valid P2MR spends failed:\n{}",
        failures.join("\n")
    );
}

#[test]
fn p2mr_spending_invalid_ids_rejected() {
    let data = load_spending();
    let invalids = data["invalidSpending"].as_array().expect("invalidSpending");
    assert_eq!(
        invalids.len(),
        11,
        "expected 11 invalidSpending objects, got {}",
        invalids.len()
    );
    assert_eq!(
        INVALID_CONTRACTS.len(),
        invalids.len(),
        "every invalidSpending id needs a contract"
    );
    let mut failures = Vec::new();
    for (id, err) in INVALID_CONTRACTS {
        let obj = invalids
            .iter()
            .find(|v| v["id"].as_str() == Some(*id))
            .unwrap_or_else(|| panic!("missing invalid id {id}"));
        let expected_err = obj["expected"]["error"].as_str().unwrap();
        if expected_err != *err {
            failures.push(format!(
                "{id}: fixture expected.error {expected_err:?} != contract {err:?}"
            ));
            continue;
        }
        let tx = parse_tx(&h2b(obj["given"]["rawTx"].as_str().unwrap()));
        let utxo = utxo_from_json(&obj["given"]["utxoSpent"]);
        assert_eq!(tx.inputs.len(), 1, "{id}: invalid vectors are one-input");
        match validate_spend(&tx, &[utxo], 0) {
            Ok(()) => failures.push(format!("{id}: validator accepted an invalid spend")),
            Err(got) if got == *err => {}
            Err(got) => failures.push(format!("{id}: got error {got:?}, expected {err:?}")),
        }
    }
    assert!(
        failures.is_empty(),
        "invalid P2MR spends failed:\n{}",
        failures.join("\n")
    );
}

#[test]
fn p2mr_spending_group0_txin_3_and_4() {
    let spending = load_spending();
    let construction_path = fixtures_dir().join("p2mr_construction.json");
    let construction_raw = std::fs::read_to_string(&construction_path)
        .unwrap_or_else(|e| panic!("read {construction_path:?}: {e}"));
    let construction: Value =
        serde_json::from_str(&construction_raw).expect("p2mr_construction.json");
    let vectors = construction["test_vectors"].as_array().unwrap();
    let different = vectors
        .iter()
        .find(|v| v["id"].as_str() == Some("p2mr_different_version_leaves"))
        .expect("construction missing p2mr_different_version_leaves");
    let group0 = &spending["scriptPathSpending"][0];
    let spends = group0["inputSpending"].as_array().unwrap();
    let txin3 = spends
        .iter()
        .find(|s| s["given"]["txinIndex"] == 3)
        .expect("group 0 txinIndex 3");
    let txin4 = spends
        .iter()
        .find(|s| s["given"]["txinIndex"] == 4)
        .expect("group 0 txinIndex 4");
    // BIP 360 0.13.0: txinIndex 3 is a signed depth-zero CHECKSIG leaf (no longer
    // p2mr_single_leaf_script_tree from the construction file).
    let tree3 = &txin3["given"]["scriptTree"];
    assert!(tree3.is_object(), "txinIndex 3 tree is not a single leaf");
    assert_eq!(
        txin3["intermediary"]["controlBlock"].as_str().map(str::len),
        Some(2),
        "txinIndex 3 control block is not the control byte alone (depth 0)"
    );
    assert_eq!(
        txin3["given"]["hashType"], 0,
        "txinIndex 3 is not SIGHASH_DEFAULT"
    );
    assert!(
        !txin3["given"]["privkey"].is_null(),
        "txinIndex 3 is not signed"
    );
    assert!(
        trees_same_scripts(
            &txin4["given"]["scriptTree"],
            &different["given"]["scriptTree"]
        ),
        "txinIndex 4 tree is not p2mr_different_version_leaves"
    );
    assert_eq!(
        txin4["intermediary"]["merkleRoot"].as_str(),
        different["intermediary"]["merkleRoot"].as_str()
    );
}

/// BIP 341: a 65-byte signature must not carry hash type 0x00
/// (SIGHASH_DEFAULT is only expressed by a 64-byte signature).
#[test]
fn p2mr_spending_explicit_default_hash_type_rejected() {
    let data = load_spending();
    let groups = data["scriptPathSpending"]
        .as_array()
        .expect("scriptPathSpending");
    let mut checked = 0;
    for group in groups {
        let tx_hex = group["auxiliary"]["fullySignedTx"]
            .as_str()
            .expect("fullySignedTx");
        let utxos: Vec<Utxo> = group["given"]["utxosSpent"]
            .as_array()
            .expect("utxosSpent")
            .iter()
            .map(utxo_from_json)
            .collect();
        for spend in group["inputSpending"].as_array().expect("inputSpending") {
            if spend["given"]["hashType"].as_u64() != Some(0) {
                continue;
            }
            let comment = spend["comment"].as_str().unwrap_or("?");
            let idx = spend["given"]["txinIndex"].as_u64().expect("txinIndex") as usize;
            let mut tx = parse_tx(&h2b(tx_hex));
            assert_eq!(validate_spend(&tx, &utxos, idx), Ok(()), "{comment}");
            assert_eq!(tx.inputs[idx].witness[0].len(), 64, "{comment}");
            tx.inputs[idx].witness[0].push(0x00);
            assert_eq!(
                validate_spend(&tx, &utxos, idx),
                Err("invalid hash type"),
                "{comment}: 65-byte signature with hash type 0x00 must be rejected"
            );
            checked += 1;
        }
    }
    assert!(checked > 0, "no signed SIGHASH_DEFAULT inputs found");
}
