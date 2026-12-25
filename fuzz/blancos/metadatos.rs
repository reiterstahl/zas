#![no_main]

libfuzzer_sys::fuzz_target!(|datos: &[u8]| zas_nucleo::fuzz::metadatos(datos));
