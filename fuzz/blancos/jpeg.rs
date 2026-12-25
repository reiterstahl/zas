#![no_main]
use libfuzzer_sys::{Corpus, fuzz_target};

fuzz_target!(|datos: &[u8]| -> Corpus {
    if zas_nucleo::fuzz::jpeg(datos) { Corpus::Keep } else { Corpus::Reject }
});
