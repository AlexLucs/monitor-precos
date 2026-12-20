// Grava o icone dentro do .exe (barra de tarefas, Explorer, atalho) no Windows.
include!("src/icone.rs");

fn main() {
    println!("cargo:rerun-if-changed=src/icone.rs");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Ok(saida) = std::env::var("OUT_DIR") else {
        return;
    };
    let arquivo = std::path::Path::new(&saida).join("monitor-precos.ico");
    if std::fs::write(&arquivo, ico(&[16, 24, 32, 48, 64, 256])).is_err() {
        println!("cargo:warning=nao consegui gravar o icone");
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon(&arquivo.to_string_lossy());
    // dados de versao (Propriedades > Detalhes); a versao vem do Cargo.toml
    r.set("FileDescription", "Monitor de Preços");
    r.set("ProductName", "Monitor de Preços");
    r.set("CompanyName", "AlexLucs");
    r.set("LegalCopyright", "Copyright (c) 2026 AlexLucs, licença MIT");
    r.set("OriginalFilename", "monitor-precos.exe");
    r.set("InternalName", "monitor-precos");
    r.set("Comments", "https://github.com/AlexLucs/monitor-precos");
    if let Err(e) = r.compile() {
        println!("cargo:warning=icone do .exe nao foi gravado: {e}");
    }
}
