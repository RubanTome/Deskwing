fn main() {
    println!("cargo:rerun-if-changed=assets/deskwing.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/deskwing.ico")
        .set("ProductName", "Deskwing")
        .set("FileDescription", "Deskwing")
        .compile()
        .expect("cannot embed the icon");
}
