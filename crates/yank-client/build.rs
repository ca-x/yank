fn main() -> Result<(), embed_resource::CompilationResult> {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=windows.rc");
        println!("cargo:rerun-if-changed=assets/yank.ico");
        embed_resource::compile_for("windows.rc", ["yank-client"], embed_resource::NONE)
            .manifest_required()?;
    }
    Ok(())
}
