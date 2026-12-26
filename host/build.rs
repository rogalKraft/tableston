//! Version, name and icon that Windows shows for Tableston.exe (Properties, Task Manager).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../installer/Tableston.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("../installer/Tableston.ico")
        .set_language(0x0409)
        .set("ProductName", "Tableston")
        .set("FileDescription", "Tableston")
        .set("LegalCopyright", "GPL-3.0-or-later");
    r.compile().expect("resource of Tableston.exe");
}
