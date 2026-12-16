"""Check count constraints with independent SMT solvers. Install cvc5 and z3-solver separately."""
import argparse
from pathlib import Path
import re
import subprocess
import tempfile
import xml.etree.ElementTree as ET


def solve(source, backend):
    if backend == "z3":
        import z3
        s = z3.Solver()
        # Use the exported assertion formulas, rather than Z3's assumption
        # interpretation of :named labels.
        s.set(timeout=5000)
        s.from_string(re.sub(r"\(! (\([^()]+\)) :named [\w-]+\)", r"\1", source))
        result = s.check()
        if result == z3.unsat:
            return None
        if result != z3.sat:
            raise RuntimeError("Z3 returned unknown")
        return {v: s.model().eval(z3.Int(v), model_completion=True).as_long()
                for v in re.findall(r"declare-const (\w+)", source)}
    import cvc5
    tm = cvc5.TermManager()
    s = cvc5.Solver(tm)
    s.setOption("produce-models", "true")
    s.setOption("tlimit-per", "5000")
    parser = cvc5.InputParser(s)
    parser.setStringInput(cvc5.InputLanguage.SMT_LIB_2_6, source, "invoice")
    symbols = parser.getSymbolManager()
    while not (cmd := parser.nextCommand()).isNull():
        response = cmd.invoke(s, symbols)
        if "error" in response:
            raise RuntimeError(response)
    result = s.checkSat()
    if result.isUnsat():
        return None
    if not result.isSat():
        raise RuntimeError("cvc5 returned unknown")
    return {str(c): int(str(s.getValue(c))) for c in symbols.getDeclaredTerms()}


def check(cli, files, backend):
    args = [cli, "prove", "--emit-smt2"]
    if len(files) > 1:
        args.append("--cross-layer")
    source = subprocess.check_output([*args, *files], text=True).split("(check-sat)")[0]
    named = {m[1]: m[0] for m in re.finditer(r"^.*:named ([\w-]+)\)\)$", source, re.M)}
    if not named:
        raise ValueError("No supported constraints")
    base = "\n".join(line for line in source.splitlines() if ":named" not in line) + "\n"

    def model(ids):
        return solve(base + "\n".join(named[k] for k in ids), backend)

    ids = list(named)
    if model(ids) is not None:
        print(backend, "satisfiable")
        return []
    for k in list(ids):
        rest = [i for i in ids if i != k]
        if model(rest) is None:
            ids = rest
    print(backend, "irreducible unsat core", ids)
    # For each removed assertion, produce a minimal document meeting the
    # remaining core. One-dimensional bounds allow independent minimisation.
    for omitted in ids:
        rest = [i for i in ids if i != omitted]
        values = model(rest)
        if values is None or sum(values.values()) > 10000:
            raise ValueError("Missing or oversized witness")
        constraints = base + "\n".join(named[k] for k in rest)
        root = ET.Element(source.splitlines()[0].split()[-1])
        for name, upper in sorted(values.items()):
            lo = 0
            while lo < upper:
                mid = (lo + upper) // 2
                if solve(constraints + f"\n(assert (<= {name} {mid}))", backend) is None:
                    lo = mid + 1
                else:
                    upper = mid
            constraints += f"\n(assert (= {name} {lo}))"
            for _ in range(lo):
                ET.SubElement(root, name[2:])
        xml = ET.tostring(root, encoding="unicode")
        with tempfile.TemporaryDirectory() as tmp:
            witness = Path(tmp) / "witness.xml"
            witness.write_text(xml, encoding="utf8")
            for key in ids:
                li, pi, ci, _ = key.split("_", 3)
                path = files[int(li[1:])]
                # Check the original rule ID in the CLI JSON, even if other
                # assertions in the same layer make the invoice invalid.
                import json
                run = subprocess.run([cli,"xray",str(witness),"--sch",str(path),"--format","json"],
                                     text=True, capture_output=True, check=True)
                report = json.loads(run.stdout)["report"]
                errors = {v["id"] for items in report["errors"].values() for v in items}
                if (key.split("_",3)[3] in errors) != (key == omitted):
                    raise RuntimeError((key, errors, xml))
                # Also exercise the normal validator for single-check layers.
                if sum(n.startswith(li+"_") for n in named) == 1:
                    status = subprocess.run([cli,"validate","--format","json","--sch",str(path),str(witness)],
                                            capture_output=True).returncode
                    if status != int(key == omitted):
                        raise RuntimeError((key,status))
        print("without", omitted, xml[:240])
    return ids


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", default="target/debug/valmatik")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--solver", choices=["cvc5","z3","both"], default="both")
    parser.add_argument("files", nargs="*")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        paths = args.files
        if args.self_test:
            paths = []
            for i, op in enumerate(["ge 2", "le 1", "ge 0"]):
                f = Path(tmp) / f"layer{i}.sch"
                f.write_text('<schema xmlns="http://purl.oclc.org/dsdl/schematron"><pattern>'
                             f'<rule context="/Invoice"><assert id="R{i}" flag="fatal" test="count(Line) {op}">'
                             f'Layer {i}</assert></rule></pattern></schema>', encoding="utf8")
                paths.append(f)
        if not paths:
            parser.error("Supply Schematron paths or --self-test")
        for backend in (["cvc5","z3"] if args.solver=="both" else [args.solver]):
            result = check(args.cli,paths,backend)
            if args.self_test and result != ["L0_P0_C0_R0","L1_P0_C0_R1"]:
                raise RuntimeError(result)


if __name__ == "__main__":
    main()
