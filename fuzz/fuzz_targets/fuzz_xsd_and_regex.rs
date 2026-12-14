//! ValMatik v1.0.0 - Created & Architected by Can Matik
#![no_main]
use libfuzzer_sys::fuzz_target;
use valmatik::CompiledRegex;

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        if s.len() <= 256 {
            if let Ok(rx) = CompiledRegex::compile(s, "") {
                let _ = rx.is_full_match(s);
            }
        }
    }
});
