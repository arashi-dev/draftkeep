fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        // Align ELF LOAD segments to 16 KB for Android 15/16/17+ page-size compatibility.
        println!("cargo:rustc-link-arg=-Wl,-z,max-page-size=16384");
        println!("cargo:rustc-link-arg=-Wl,-z,common-page-size=16384");
    }
    compile_sqlite3mc();
    tauri_build::build();
}

fn compile_sqlite3mc() {
    let source_dir = sqlite3mc_src::source_dir();
    let sqlite_c = source_dir.join(sqlite3mc_src::SOURCE_FILE);
    let sqlite_h = source_dir.join(sqlite3mc_src::HEADER_FILE);

    println!("cargo:rerun-if-changed={}", sqlite_c.display());
    println!("cargo:rerun-if-changed={}", sqlite_h.display());

    let mut build = cc::Build::new();
    build
        .file(&sqlite_c)
        .include(&source_dir)
        .opt_level(2)
        .warnings(false)
        .define("SQLITE_ENABLE_FTS5", Some("1"))
        .define("SQLITE_ENABLE_COLUMN_METADATA", Some("1"))
        .define("SQLITE_ENABLE_JSON1", Some("1"))
        .define("SQLITE_ENABLE_UNLOCK_NOTIFY", Some("1"))
        .define("SQLITE_THREADSAFE", Some("1"))
        .define("SQLITE_DEFAULT_MEMSTATUS", Some("0"))
        .define("SQLITE_SECURE_DELETE", Some("1"))
        .define("SQLITE_TEMP_STORE", Some("3"))
        // Default cipher scheme: ChaCha20-Poly1305 (no OpenSSL dependency)
        .define("CODEC_TYPE", Some("CODEC_TYPE_CHACHA20"));

    if std::env::var("CARGO_CFG_TARGET_FAMILY").as_deref() == Ok("unix") {
        build.define("HAVE_USLEEP", Some("1"));
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        // DraftKeep uses ChaCha20-Poly1305; omit ARM AES/AEGIS hardware intrinsics so sqlite3mc
        // compiles cleanly across Android NDK toolchains (including NDK 23 + API 24).
        build.define("SQLITE3MC_OMIT_AES_HARDWARE_SUPPORT", Some("1"));
        build.define("HAVE_CIPHER_AEGIS", Some("0"));
    }

    build.compile("sqlite3mc");
}
