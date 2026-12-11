// Incrusta el icono y los metadatos de versión en el ejecutable de Windows.
fn main() {
    println!("cargo:rerun-if-changed=assets/awilmaka.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/awilmaka.ico");
        res.set("ProductName", "Awilmaka");
        res.set("FileDescription", "Awilmaka - Sticker Studio");
        if let Err(e) = res.compile() {
            println!("cargo:warning=No se pudo incrustar el icono de Windows: {e}");
        }
    }
}
