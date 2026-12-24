fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon/earth.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon_with_id("../../assets/icon/earth.ico", "1")
        .set("ProductName", "Terra")
        .set("FileDescription", "Terra")
        .compile()
        .expect("windows resource");
}
