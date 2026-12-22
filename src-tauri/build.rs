fn main() {
    // Cliente OAuth de Google para Gmail («id secreto»): de google-oauth.txt (fuera del repositorio,
    // lo crea registrar-google.ps1) o de la variable MAILC_GOOGLE_OAUTH (secreto de GitHub en CI).
    println!("cargo:rerun-if-changed=google-oauth.txt");
    println!("cargo:rerun-if-env-changed=MAILC_GOOGLE_OAUTH");
    let v = std::fs::read_to_string("google-oauth.txt").ok().or_else(|| std::env::var("MAILC_GOOGLE_OAUTH").ok()).unwrap_or_default();
    let v = v.split_whitespace().collect::<Vec<_>>().join(" ");
    if !v.is_empty() {
        println!("cargo:rustc-env=MAILC_GOOGLE_OAUTH={v}");
    }
    tauri_build::build()
}
