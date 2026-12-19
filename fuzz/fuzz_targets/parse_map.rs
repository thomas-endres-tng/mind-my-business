//! Untrusted `.mm` input must never panic. Anything accepted must be a valid
//! document whose canonical output re-parses to the identical output.

#![no_main]

use libfuzzer_sys::fuzz_target;
use mindmap_format::{parse_bytes, serialize};

fuzz_target!(|data: &[u8]| {
    let Ok(result) = parse_bytes(data) else {
        return;
    };
    assert!(result.document.validate().is_ok());
    let out = serialize(&result.document);
    let again = parse_bytes(out.as_bytes()).expect("canonical output must parse");
    assert_eq!(serialize(&again.document), out);
});
