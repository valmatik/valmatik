# Experimental verification

Use the [formal workflow](../.github/workflows/formal-verify.yml) on the prove-next branch. The checks do not run during website deployments. This directory references the same integer kernels used in VmDecimal, with no duplicate Lean implementation.

* Kani checks signed tenth rounding for i16 inputs, scalar name boundaries for u8 inputs, four-byte line indexes including CRLF, the decimal comparison operator for i8 operands and lower-bound inference for counts. These are bounded properties.
* Charon and Aeneas extract round_parts and add_units into Kernels.lean. The workflow compiles Proofs.lean against the generated file. The error bound assumes a positive half-step, a bounded remainder and room for a one-unit adjustment. The addition theorem covers every aligned signed 128-bit input pair. This leaves scale alignment, parsing and full accounting propagation outside the theorem.
* Run `cargo build --locked --bin valmatik` then `python tools/smt_prove.py --self-test` with the Python versions pinned in the workflow. The two backends independently check the same integer constraints, minimize the conflicting subset by deletion and recheck concrete XML examples using the CLI.

For one root context and direct child counts use `valmatik prove --emit-smt2 --cross-layer a.sch b.sch`. Each pattern must have a single rule. The output concerns documents with that root. This fragment excludes general XPath, decimal tax formulas, string constraints and attributes. Use `valmatik prove --proven-only --xsd invoice.xsd rules.sch` for anchored element paths and simple cardinality bounds. The bridge declines complex paths and treats open content as uncertain. All static truth results assume successful XPath evaluation.
