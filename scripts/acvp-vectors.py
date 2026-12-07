#!/usr/bin/env python3
"""Write the NIST ACVP subset under tests/vectors/acvp/ used by tests/acvp.rs.

Source: usnistgov/ACVP-Server, gen-val/json-files/<set>/internalProjection.json
at tag v1.1.0.44 (commit c719d09ba78c58c8a2083f0967c23fafb2e088bc). Each file
is checked against the SHA-256 recorded below before anything is written.

Usage:
  python3 scripts/acvp-vectors.py              # download the six files
  python3 scripts/acvp-vectors.py --from DIR   # DIR/<set>/internalProjection.json

Selection, per parameter set (ML-DSA-44 and SLH-DSA-SHA2-128s):

  keyGen  Every case.
  sigGen  Every case in pure external mode with an empty context. That is
  sigVer  the only mode the bindings expose, so these run directly.
  other   From every other sigGen and sigVer group that carries a message
          (non-empty context, pre-hash, internal interface), the valid case
          with the shortest message. A valid signature in another mode must
          not verify through the bindings (FIPS 204 and FIPS 205 put the mode
          and the context in front of the message).

The output is deterministic: rerunning the script rewrites identical files.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "tests" / "vectors" / "acvp"

REPOSITORY = "https://github.com/usnistgov/ACVP-Server"
TAG = "v1.1.0.44"
COMMIT = "c719d09ba78c58c8a2083f0967c23fafb2e088bc"
BASE = f"https://raw.githubusercontent.com/usnistgov/ACVP-Server/{COMMIT}/gen-val/json-files"

FILES = {
    "ML-DSA-keyGen-FIPS204": "d4f2771fcb883f8cb77503b6e10416b0e2d4f7c20f5cd4998fa387a3b8ac9c8c",
    "ML-DSA-sigGen-FIPS204": "ba88872cab864233a00a440bd8702fc6592ab28c46f556d608c82e36a6b0d3b6",
    "ML-DSA-sigVer-FIPS204": "4854f7925098fab1a5d934ad9d18c7173588257fded326749977630d5fe9173a",
    "SLH-DSA-keyGen-FIPS205": "37e3005b8c9592ea602157e46eb7d9cd17d95455b9c5fc0c1a1a4726609c8592",
    "SLH-DSA-sigGen-FIPS205": "88ebee9d9aa95a38cd4ecf6c0bb63668782c3af9a931acbcd6364f86e6693347",
    "SLH-DSA-sigVer-FIPS205": "fc63f0985992bad1e68d24a74b3eec2b82199b4a94b06ba7195b61c44ec092d0",
}

# (output file, ACVP parameter set, family prefix of the ACVP sets)
PARAMETER_SETS = [
    ("ml_dsa_44.json", "ML-DSA-44", "ML-DSA", "FIPS204"),
    ("slh_dsa_sha2_128s.json", "SLH-DSA-SHA2-128s", "SLH-DSA", "FIPS205"),
]


def load(acvp_set: str, from_dir: Path | None) -> dict:
    if from_dir is None:
        url = f"{BASE}/{acvp_set}/internalProjection.json"
        print(f"fetching {url}", file=sys.stderr)
        with urllib.request.urlopen(url) as response:
            data = response.read()
    else:
        data = (from_dir / acvp_set / "internalProjection.json").read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    if digest != FILES[acvp_set]:
        sys.exit(f"{acvp_set}: SHA-256 {digest}, expected {FILES[acvp_set]}")
    return json.loads(data)


def mode(group: dict) -> str:
    if group["signatureInterface"] == "internal":
        return "internal"
    return f"external/{group['preHash']}"


def runnable(group: dict, case: dict) -> bool:
    return mode(group) == "external/pure" and case.get("context") == ""


def groups(document: dict, parameter_set: str) -> list[dict]:
    return [g for g in document["testGroups"] if g["parameterSet"] == parameter_set]


def keygen_cases(document: dict, parameter_set: str) -> list[dict]:
    fields = ["seed", "skSeed", "skPrf", "pkSeed", "pk", "sk"]
    return [
        {"tgId": g["tgId"], "tcId": c["tcId"], **{f: c[f] for f in fields if f in c}}
        for g in groups(document, parameter_set)
        for c in g["tests"]
    ]


def signature_case(group: dict, case: dict, valid: bool, with_sk: bool) -> dict:
    out = {
        "tgId": group["tgId"],
        "tcId": case["tcId"],
        "mode": mode(group),
        "context": case.get("context"),
        "message": case["message"],
        "pk": case["pk"],
        "signature": case["signature"],
        "valid": valid,
    }
    if "reason" in case:
        out["reason"] = case["reason"]
    if with_sk:
        out["sk"] = case["sk"]
    return out


def signature_cases(document: dict, parameter_set: str, verify_set: bool) -> list[dict]:
    selected = []
    for group in groups(document, parameter_set):
        if group.get("externalMu"):
            continue  # These cases carry mu instead of a message.
        cases = group["tests"]
        direct = [c for c in cases if runnable(group, c)]
        for case in direct:
            valid = case["testPassed"] if verify_set else True
            selected.append(signature_case(group, case, valid, with_sk=not verify_set))
        others = [
            c
            for c in cases
            if not runnable(group, c) and (c["testPassed"] if verify_set else True)
        ]
        if others:
            shortest = min(others, key=lambda c: (len(c["message"]), c["tcId"]))
            selected.append(signature_case(group, shortest, True, with_sk=False))
    return selected


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--from", dest="from_dir", type=Path, help="directory with the ACVP files")
    args = parser.parse_args()

    documents = {s: load(s, args.from_dir) for s in FILES}
    OUT.mkdir(parents=True, exist_ok=True)
    for file_name, parameter_set, family, fips in PARAMETER_SETS:
        sets = {op: f"{family}-{op}-{fips}" for op in ("keyGen", "sigGen", "sigVer")}
        vectors = {
            "source": {
                "repository": REPOSITORY,
                "tag": TAG,
                "commit": COMMIT,
                "files": {
                    f"gen-val/json-files/{s}/internalProjection.json": FILES[s]
                    for s in sets.values()
                },
                "generator": "scripts/acvp-vectors.py",
            },
            "parameterSet": parameter_set,
            "keyGen": keygen_cases(documents[sets["keyGen"]], parameter_set),
            "sigGen": signature_cases(documents[sets["sigGen"]], parameter_set, False),
            "sigVer": signature_cases(documents[sets["sigVer"]], parameter_set, True),
        }
        path = OUT / file_name
        path.write_text(json.dumps(vectors, indent=1) + "\n", encoding="utf-8", newline="\n")
        counts = {op: len(vectors[op]) for op in ("keyGen", "sigGen", "sigVer")}
        print(f"{path.relative_to(ROOT)}: {counts}", file=sys.stderr)


if __name__ == "__main__":
    main()
