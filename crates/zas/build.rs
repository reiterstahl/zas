fn main() {
    println!("cargo:rerun-if-changed=recursos");
    println!("cargo:rerun-if-changed=../../arte/zas.ico");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        embed_resource::compile("recursos/zas.rc", embed_resource::NONE)
            .manifest_required()
            .expect("no se pudieron incluir el icono y el manifiesto");
    }
}
