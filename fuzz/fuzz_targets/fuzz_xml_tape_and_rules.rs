//! ValMatik v1.0.0 - Created & Architected by Can Matik
#![no_main]
use libfuzzer_sys::fuzz_target;
use std::sync::OnceLock;
use valmatik::{DocumentTape, ValMatikPipeline};

static PIPELINE: OnceLock<ValMatikPipeline> = OnceLock::new();

fuzz_target!(|data: &[u8]| {
    let pipe = PIPELINE.get_or_init(|| {
        let mut p = ValMatikPipeline::new("LibFuzzer CEN+Peppol");
        let _ = p.add_sch_file(std::path::Path::new("../rules/CEN-EN16931-UBL.sch"), "CEN", "cen");
        p
    });
    let mut tape = DocumentTape::with_capacity(128);
    let _ = valmatik_tape::simd_indexer::index_xml_into_tape(data, &mut tape);
    let _ = valmatik_tape::json_indexer::index_json_into_tape(data, &mut tape);
    let _ = pipe.validate_bytes(data);
});
