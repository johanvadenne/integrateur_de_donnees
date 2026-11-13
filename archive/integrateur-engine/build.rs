fn main() -> Result<(), Box<dyn std::error::Error>> {
    // protoc fourni par la crate vendored : aucune installation système requise
    std::env::set_var("PROTOC", protoc_bin_vendored::protoc_bin_path()?);
    tonic_build::configure()
        .build_client(false) // le moteur est uniquement serveur
        .compile_protos(&["proto/engine.proto"], &["proto"])?;
    Ok(())
}
