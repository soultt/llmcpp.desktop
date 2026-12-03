// Tell cargo to re-run if icon changes
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");

    // Embed icon as Windows resource
    let mut res = winres::WindowsResource::new();
    res.set_icon("assets/icon.ico");
    res.compile().unwrap();
}
