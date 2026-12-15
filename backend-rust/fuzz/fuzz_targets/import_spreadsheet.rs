#![no_main]
//! The importer contains panics from the spreadsheet library and reports a
//! damaged file; restore the default hook so libFuzzer only stops on panics
//! that escape, hangs and excessive memory use.
libfuzzer_sys::fuzz_target!(
    init: {
        std::panic::set_hook(Box::new(|_| {}));
    },
    |data: &[u8]| {
        let _ = statsem_engine::dataset_import::read_bytes("xlsx", data, None);
        let _ = statsem_engine::dataset_import::read_bytes("xls", data, None);
        let _ = statsem_engine::dataset_import::read_bytes("xlsb", data, None);
    }
);
