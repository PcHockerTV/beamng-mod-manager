fn main() {
    shared_index_key();
    tauri_build::build()
}

/// Gemeinsamer Schlüssel für die Mod-Index-API aus der Umgebung (GitHub-Secret), nie aus dem Repo.
/// Er landet nur verschleiert im Programm. Das hält Zufallsfunde ab, ist aber keine Geheimhaltung:
/// Die App muss ihn selbst lesen können, also kann es jeder andere mit etwas Aufwand auch.
fn shared_index_key() {
    const VAR: &str = "BEAMNG_API_KEY";
    println!("cargo:rerun-if-env-changed={VAR}");
    let key = std::env::var(VAR).unwrap_or_default();
    let key = key.trim().as_bytes();
    if !key.iter().all(u8::is_ascii_graphic) {
        panic!("{VAR} enthält unerlaubte Zeichen (Leerzeichen, Umbruch?)");
    }
    let mut x: u32 = 0x9E37_79B9;
    let pad: Vec<u8> = key
        .iter()
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 11) as u8
        })
        .collect();
    let mixed: Vec<u8> = key.iter().zip(&pad).map(|(k, p)| k ^ p).collect();
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("shared_index_key.rs");
    std::fs::write(out, format!("static SHARED_MIXED: &[u8] = &{mixed:?};\nstatic SHARED_PAD: &[u8] = &{pad:?};\n")).unwrap();
}
