fn main() {
    println!("cargo:rerun-if-env-changed=EMOJIPAD_RELEASE_REPO");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=../assets/EmojiPad.ico");
    // Fail the build rather than quietly ship an EXE without its icon.
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_required().expect("Embed EmojiPad icon resources");
    slint_build::compile_with_config(
        "ui/studio.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent-dark".into()),
    ).expect("Compile EmojiPad Studio UI");
}
