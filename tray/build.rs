fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=../assets/EmojiPad.ico");
    println!("cargo:rerun-if-changed=../assets/EmojiPadAmber.ico");
    println!("cargo:rerun-if-changed=../assets/EmojiPadGray.ico");
    // Fail the build rather than quietly ship an EXE without its icon.
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_required().expect("Embed EmojiPad icon resources");
}
