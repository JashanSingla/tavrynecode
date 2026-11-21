fn main() {
    #[cfg(windows)]
    {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let packaging = manifest.join("../../packaging/windows");
        let resource = packaging.join("tavryne.rc");
        println!("cargo:rerun-if-changed={}", resource.display());
        println!(
            "cargo:rerun-if-changed={}",
            packaging.join("icon.ico").display()
        );
        embed_resource::compile(&resource, embed_resource::ParamsIncludeDirs(&[packaging]))
            .manifest_optional()
            .unwrap();
    }
}
