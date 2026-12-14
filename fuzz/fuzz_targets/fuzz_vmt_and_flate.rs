//! ValMatik v1.0.0 - Created & Architected by Can Matik
#![no_main]
use libfuzzer_sys::fuzz_target;
use valmatik::{
    BorrowedTape, DocumentTape, decode_direct_any, decode_vmt_to_arena_and_tape, decode_vmpack,
    extract_facturx_from_pdf,
};

fuzz_target!(|data: &[u8]| {
    let mut tape = DocumentTape::with_capacity(64);
    let _ = decode_vmt_to_arena_and_tape(data, &mut tape);
    let _ = BorrowedTape::open(data);
    let _ = decode_direct_any(data);
    let _ = extract_facturx_from_pdf(data);
    let _ = valmatik_tape::flate::zlib_or_raw_decompress(data);
    let _ = decode_vmpack(data);
});
