# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
set -eu
cpu=${CPU:-1}
lab=${LAB:-../valmatik-v4.1.0/target/release/examples/lab}
rules=${RULES:-../valmatik-v4.1.0/rules}
run_one(){
 n=$1
 m=$2
 echo "Starting $m $n $(date -u)" >&2
 case "$m" in
 rust) taskset -c "$cpu" "$lab" bench bench.tar "$rules/CEN-EN16931-UBL.sch" "$rules/PEPPOL-EN16931-UBL.sch" >rust$n.log ;;
 js) taskset -c "$cpu" node bench.js 10 >js$n.log ;;
 he) taskset -c "$cpu" java -cp '../saxon/*' Bench.java 10 >he$n.log ;;
 esac
 echo "$m $n $(tail -1 "$m$n.log")" >&2
}
if [ "${SKIP_FIRST:-0}" = 0 ];then run_one 1 js;fi
run_one 1 he
run_one 1 rust
