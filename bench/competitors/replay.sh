# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
set -eu
sha256sum -c inputs.sha256
unzip -oq sx.jar -d sx
npm ci --ignore-scripts --no-audit --no-fund
bash compile.sh
python3 prep.py
export LAB=../valmatik-v4.1.0/target/release/examples/lab
(cd ../valmatik-v4.1.0 && cargo build --release --locked --example lab)
"$LAB" audit bench.tar ../valmatik-v4.1.0/rules/CEN-EN16931-UBL.sch ../valmatik-v4.1.0/rules/PEPPOL-EN16931-UBL.sch >rust.tsv
bash time.sh
python3 verify.py .
