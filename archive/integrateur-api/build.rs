fn main() -> Result<(), Box<dyn std::error::Error>> {
    // protoc fourni par la crate vendored : aucune installation système requise
    std::env::set_var("PROTOC", protoc_bin_vendored::protoc_bin_path()?);
    tonic_build::configure()
        .build_server(false) // l'API est uniquement cliente du moteur
        .compile_protos(&["proto/engine.proto"], &["proto"])?;
    Ok(())
}
