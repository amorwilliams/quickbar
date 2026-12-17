#!/usr/bin/env python3
"""Generate latest.json for Quickbar releases (dual signature)."""
from __future__ import annotations

import argparse
import base64
import hashlib
import json
import sys
from datetime import datetime, timezone
from pathlib import Path


def die(msg: str, code: int = 1) -> None:
    print(f"error: {msg}", file=sys.stderr)
    raise SystemExit(code)


def read_text(path: Path) -> str:
    if not path.is_file():
        die(f"missing file: {path}")
    text = path.read_text(encoding="utf-8").strip()
    if not text:
        die(f"empty file: {path}")
    return text


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def validate_legacy_sig(sig: str) -> None:
    if len(sig) < 32:
        die("legacy signature too short")


def validate_ed25519_sig(sig: str) -> bytes:
    try:
        raw = base64.b64decode(sig, validate=True)
    except Exception as e:
        die(f"ed25519 signature not valid base64: {e}")
    if len(raw) != 64:
        die(f"ed25519 signature must be 64 bytes, got {len(raw)}")
    return raw


def validate_sha256(hex_digest: str) -> None:
    if len(hex_digest) != 64 or any(c not in "0123456789abcdef" for c in hex_digest):
        die(f"sha256 must be 64 lowercase hex chars, got {hex_digest!r}")


def verify_ed25519(file_path: Path, sig_raw: bytes, public_key_b64: str) -> None:
    # Prefer cryptography if available; otherwise shell out to swift verify helper.
    try:
        pub = base64.b64decode(public_key_b64, validate=True)
    except Exception as e:
        die(f"public key not valid base64: {e}")
    if len(pub) != 32:
        die(f"public key must be 32 bytes, got {len(pub)}")

    # Use openssl if available for Ed25519 verify without third-party deps.
    import subprocess
    import tempfile

    data = file_path.read_bytes()
    with tempfile.TemporaryDirectory() as td:
        td_path = Path(td)
        msg = td_path / "msg.bin"
        sig = td_path / "sig.bin"
        pub_raw = td_path / "pub.bin"
        msg.write_bytes(data)
        sig.write_bytes(sig_raw)
        pub_raw.write_bytes(pub)
        # Build SPKI for Ed25519 public key (ASN.1 prefix + 32 bytes)
        spki_prefix = bytes.fromhex("302a300506032b6570032100")
        pub_der = td_path / "pub.der"
        pub_der.write_bytes(spki_prefix + pub)
        # Convert DER to PEM
        pem = td_path / "pub.pem"
        r = subprocess.run(
            ["openssl", "pkey", "-pubin", "-inform", "DER", "-in", str(pub_der), "-out", str(pem)],
            capture_output=True,
            text=True,
        )
        if r.returncode != 0:
            # Fall back to calling swift signer if openssl fails
            die(
                "openssl could not parse Ed25519 public key; "
                "re-run with swift scripts/update-signer.swift verify separately"
            )
        r2 = subprocess.run(
            [
                "openssl",
                "pkeyutl",
                "-verify",
                "-pubin",
                "-inkey",
                str(pem),
                "-rawin",
                "-in",
                str(msg),
                "-sigfile",
                str(sig),
            ],
            capture_output=True,
            text=True,
        )
        if r2.returncode != 0:
            die(f"ed25519 verify failed: {r2.stderr.strip() or r2.stdout.strip()}")


def main() -> None:
    p = argparse.ArgumentParser(description="Generate Quickbar latest.json")
    p.add_argument("--version", required=True)
    p.add_argument("--notes", default="")
    p.add_argument("--url", required=True, help="Download URL for Quickbar.app.tar.gz")
    p.add_argument(
        "--platforms",
        default="darwin-aarch64,darwin-x86_64",
        help="Comma-separated platform keys",
    )
    p.add_argument("--file", type=Path, help="Tarball path (for sha256)")
    p.add_argument("--sha256", help="Precomputed lowercase hex sha256")
    p.add_argument("--legacy-signature-file", type=Path, required=True)
    p.add_argument("--ed25519-signature-file", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--pub-date", help="ISO-8601 UTC; default now")
    p.add_argument(
        "--verify-ed25519",
        metavar="PUBLIC_KEY_B64",
        help="Optionally verify Ed25519 signature against this public key",
    )
    args = p.parse_args()

    if not args.notes:
        args.notes = f"Quickbar v{args.version} (macOS universal)"

    legacy = read_text(args.legacy_signature_file)
    validate_legacy_sig(legacy)
    ed25519 = read_text(args.ed25519_signature_file)
    sig_raw = validate_ed25519_sig(ed25519)

    if args.sha256:
        sha = args.sha256.lower()
    elif args.file:
        sha = sha256_file(args.file)
    else:
        die("provide --sha256 or --file")
    validate_sha256(sha)

    if args.verify_ed25519:
        if not args.file:
            die("--verify-ed25519 requires --file")
        verify_ed25519(args.file, sig_raw, args.verify_ed25519)

    pub_date = args.pub_date or datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    platforms = {}
    for key in [x.strip() for x in args.platforms.split(",") if x.strip()]:
        platforms[key] = {
            "signature": legacy,
            "url": args.url,
            "sha256": sha,
            "signatureEd25519": ed25519,
        }

    doc = {
        "version": args.version,
        "notes": args.notes,
        "pub_date": pub_date,
        "platforms": platforms,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(doc, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote {args.out}")


if __name__ == "__main__":
    main()
