fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon/earth.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon_with_id("../../assets/icon/earth.ico", "1")
        .set("ProductName", "Earth")
        .set("FileDescription", "Earth")
        .compile()
        .expect("windows resource");
}
