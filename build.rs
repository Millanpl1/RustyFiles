fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", config).expect("la interfaz no compila");
    println!("cargo:rerun-if-changed=ui/icono.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("ui/icono.ico");
        r.set("ProductName", "Explorador");
        r.set("FileDescription", "Explorador de archivos");
        r.set("CompanyName", "Millanpl1");
        r.set("LegalCopyright", "© 2026 Millanpl1. Todos los derechos reservados.");
        r.compile().expect("no se pudo incrustar el icono");
    }
}
