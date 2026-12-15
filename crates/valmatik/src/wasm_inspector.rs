// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! The browser owns a private instance. It copies a rule pack followed by UTF-8 source
//! into this instance's Vec and reads the response before the next call.
#![forbid(unsafe_code)]
use crate::{ValMatikPipeline, xray};
use std::cell::RefCell;
thread_local! {static BUFFER:RefCell<Vec<u8>>=const {RefCell::new(Vec::new())};}
#[used]
static RESERVE: extern "C" fn(usize) -> usize = vm_inspect_reserve;
#[used]
static RUN: extern "C" fn(usize) -> usize = vm_inspect_run;
#[used]
static SIZE: extern "C" fn() -> usize = vm_inspect_size;
#[inline(never)]
pub extern "C" fn vm_inspect_reserve(size: usize) -> usize {
    BUFFER.with(|v| {
        let mut buf = v.borrow_mut();
        buf.clear();
        if size > 32 * 1024 * 1024 || buf.try_reserve(size).is_err() {
            return 0;
        }
        buf.resize(size, 0);
        buf.as_mut_ptr() as usize
    })
}
#[inline(never)]
pub extern "C" fn vm_inspect_run(split: usize) -> usize {
    BUFFER.with(|v| {
        let mut buf = v.borrow_mut();
        let result = (|| -> Result<String, String> {
            let (pack, raw) = buf.split_at_checked(split).ok_or("Invalid input length")?;
            let mut pipe = ValMatikPipeline::new("Offline");
            if !pack.is_empty() {
                pipe.add_vmpack_bytes(pack)?;
            }
            if !pack.is_empty() && pipe.layers.is_empty() {
                return Err("No loaded rules".into());
            }
            let view = xray::inspect(&pipe, raw)?;
            Ok(view.states())
        })();
        *buf = result
            .unwrap_or_else(|e| format!(r#"{{"error":{}}}"#, xray::q(&e)))
            .into_bytes();
        buf.as_ptr() as usize
    })
}
#[inline(never)]
pub extern "C" fn vm_inspect_size() -> usize {
    BUFFER.with(|v| v.borrow().len())
}

// Encode an edited XML copy without overwriting its original wire packet.
#[used]
static ENCODE: extern "C" fn() -> usize = vm_encode_vmt;
#[inline(never)]
pub extern "C" fn vm_encode_vmt() -> usize {
    BUFFER.with(|v| {
        let mut buf = v.borrow_mut();
        let Ok((bytes, _)) = crate::encode_xml_or_json_to_vmt(&buf, false) else {
            buf.clear();
            return 0;
        };
        *buf = bytes;
        buf.as_ptr() as usize
    })
}

// On-demand counterfactual dry-run of candidate byte-range edits on an unsigned working copy.
// Buffer layout: [pack (pack_len)] [raw xml (raw_len)] [UTF-8 lines: "byte_start\tbyte_end\tvalue\n"]
#[used]
static SIMULATE: extern "C" fn(usize, usize) -> usize = vm_simulate_edits;
#[inline(never)]
pub extern "C" fn vm_simulate_edits(pack_len: usize, raw_len: usize) -> usize {
    BUFFER.with(|v| {
        let mut buf = v.borrow_mut();
        let result = (|| -> Result<String, String> {
            let (pack, rest) = buf.split_at_checked(pack_len).ok_or("Invalid pack length")?;
            let (raw, spec_bytes) = rest.split_at_checked(raw_len).ok_or("Invalid document length")?;
            let spec_str = std::str::from_utf8(spec_bytes).map_err(|_| "Invalid edit specification")?;
            let mut edits = Vec::new();
            for line in spec_str.lines() {
                if line.is_empty() {
                    continue;
                }
                let mut parts = line.splitn(3, '\t');
                let s: usize = parts
                    .next()
                    .and_then(|x| x.parse().ok())
                    .ok_or("Invalid edit start offset")?;
                let e: usize = parts
                    .next()
                    .and_then(|x| x.parse().ok())
                    .ok_or("Invalid edit end offset")?;
                let to = parts.next().ok_or("Missing replacement value")?.to_string();
                edits.push((s, e, to));
            }
            let mut pipe = ValMatikPipeline::new("Offline");
            if !pack.is_empty() {
                pipe.add_vmpack_bytes(pack)?;
            }
            let diff = xray::simulate_raw_edits(&pipe, raw, &edits)?;
            Ok(diff.json())
        })();
        *buf = result
            .unwrap_or_else(|e| format!(r#"{{"error":{}}}"#, xray::q(&e)))
            .into_bytes();
        buf.as_ptr() as usize
    })
}
