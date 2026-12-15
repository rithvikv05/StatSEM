#![no_main]
//! Any byte string must produce a dataset or an error, never a panic or hang.
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = statsem_engine::dataset_import::read_bytes("sav", data, None);
});
