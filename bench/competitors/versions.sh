# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
set -eu
for v in 5.0.0 4.1.0; do
 (cd "../valmatik-v$v" && cargo build --locked --release --example lab)
 for k in CEN PEPPOL;do cmp "../valmatik-v$v/rules/$k-EN16931-UBL.sch" "../valmatik-v4.1.0/rules/$k-EN16931-UBL.sch";done
done
layers="../valmatik-v5.0.0/rules/CEN-EN16931-UBL.sch ../valmatik-v5.0.0/rules/PEPPOL-EN16931-UBL.sch"
../valmatik-v5.0.0/target/release/examples/lab audit bench.tar $layers >v5.tsv
for n in 1 2 3; do
 taskset -c "${CPU:-1}" ../valmatik-v5.0.0/target/release/examples/lab bench bench.tar $layers >v5$n.log
 taskset -c "${CPU:-1}" ../valmatik-v4.1.0/target/release/examples/lab bench bench.tar $layers >v41$n.log
done
python3 verify.py .
