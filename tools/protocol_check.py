# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
"""Exercise the Community Edition stdio LSP, read-only X-Ray CLI, and static rule prover."""
from pathlib import Path
import json
import subprocess
import sys

exe = sys.argv[1]
opts = ["--sch", "examples/xray/total.sch"]
xml = Path("examples/xray/invoice.xml").read_text(encoding="utf-8")


def msg(m, p, n=None):
    d = {"jsonrpc": "2.0", "method": m, "params": p}
    if n is not None:
        d["id"] = n
    return json.dumps(d, ensure_ascii=False).encode("utf-8")


# 1. Verify LSP over stdio
p = subprocess.Popen(
    [exe, "lsp", *opts],
    stdin=subprocess.PIPE,
    stdout=subprocess.PIPE,
    stderr=subprocess.PIPE,
)
uri = "file:///invoice.xml"


def lsp(m, params, n=None):
    raw = msg(m, params, n)
    p.stdin.write(b"Content-Length: %d\r\n\r\n" % len(raw) + raw)
    p.stdin.flush()
    size = int(p.stdout.readline().split(b":")[1])
    assert p.stdout.readline() == b"\r\n"
    return json.loads(p.stdout.read(size))


def open_doc(s):
    return lsp(
        "textDocument/didOpen", dict(textDocument=dict(uri=uri, version=1, text=s))
    )["params"]["diagnostics"]


init = lsp("initialize", {}, 1)["result"]
assert init["capabilities"]["textDocumentSync"] == 2
assert init["capabilities"]["hoverProvider"] is True
assert init["capabilities"]["codeActionProvider"] is False

diag = open_doc(xml)[0]
assert diag["code"] == "BR-CO-10" and len(diag["relatedInformation"]) == 2
assert diag["range"]["start"] == {"line": 16, "character": 46}

doc = {"uri": uri}
hover = lsp("textDocument/hover", dict(textDocument=doc, position=diag["range"]["start"]), 2)
assert "BT-106" in hover["result"]["contents"]["value"]

actions = lsp("textDocument/codeAction", dict(textDocument=doc, range=diag["range"]), 3)
assert actions["result"] == []


def change(v, s, r=None):
    c = {"text": s}
    if r:
        c["range"] = r
    return lsp(
        "textDocument/didChange",
        dict(textDocument=dict(uri=uri, version=v), contentChanges=[c]),
    )["params"]["diagnostics"]


assert not change(2, "100.00", diag["range"])
assert change(3, "115.00", diag["range"])[0]["code"] == "BR-CO-10"
assert change(4, "<root>ç😀<a>7</b></root>")[0]["relatedInformation"]
assert not change(5, xml.replace("150.00", "100.00"))
assert not lsp("textDocument/didClose", dict(textDocument=doc))["params"]["diagnostics"]
lsp("shutdown", {}, 4)
p.stdin.write(b'Content-Length: 33\r\n\r\n{"jsonrpc":"2.0","method":"exit"}')
p.stdin.close()
assert p.wait(timeout=5) == 0
print("PASS LSP initialization, UTF-16 ranges, contributors, hover, incremental edits, recovery and close")

# 2. Verify read-only X-Ray CLI outputs (pretty, json, sarif, github, html)
for fmt, needle in [
    ("pretty", "expected sum 100.00"),
    ("json", '"patch":null'),
    ("sarif", "relatedLocations"),
    ("github", "::error file="),
    ("html", "BT-106"),
]:
    res = subprocess.run(
        [exe, "xray", "examples/xray/invoice.xml", *opts, "--format", fmt],
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=True,
    )
    assert needle in res.stdout, f"Missing {needle!r} in xray --format {fmt}"
print("PASS Read-Only X-Ray outputs (pretty, json, sarif, github, html)")

# 3. Verify static rule prover and anonymizer CLI
prove_res = subprocess.run(
    [exe, "prove", "rules/en16931/EN16931-CII-validation-preprocessed.sch"],
    capture_output=True,
    text=True,
    encoding="utf-8",
    check=True,
)
assert "CII-SR-039" in prove_res.stdout or "shadow" in prove_res.stdout.lower()
anon_res = subprocess.run(
    [exe, "anonymize", "fixtures/official/peppol.xml"],
    capture_output=True,
    text=True,
    encoding="utf-8",
    check=True,
)
assert "SYNTHETIC-CORP-" in anon_res.stdout or "SYN-INV-" in anon_res.stdout
print("PASS CLI static rule prover and offline anonymizer")
