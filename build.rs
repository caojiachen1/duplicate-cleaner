fn main() {
    println!("cargo:rerun-if-changed=app.ico");
    winresource::WindowsResource::new()
        .set_icon("app.ico")
        .set("FileDescription", "重复文件清理")
        .set("ProductName", "Duplicate Cleaner · GPUI")
        .compile()
        .unwrap();
}
