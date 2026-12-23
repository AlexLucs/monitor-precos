//! Fase 5: o que depende do Windows (bandeja, notificacao, iniciar com o Windows,
//! mostrar/esconder a janela). Fora do Windows tudo vira "nao faz nada", para o
//! cargo test e as capturas de tela no Linux.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

/// Porta local preferida para o pedido "mostrar" da segunda instancia.
const PORTA_UNICA: u16 = 47_613;
#[cfg_attr(not(windows), allow(dead_code))]
const NOME_RUN: &str = "MonitorPrecos";
pub const ARG_BANDEJA: &str = "--bandeja";
/// Identidade do app no Windows (a mesma gravada no atalho pelo instalador).
pub const AUMID: &str = "AlexLucs.MonitorPrecos";
const PEDIDO_MOSTRAR: &[u8] = b"mostrar";

/// Icone n x n (RGBA) para a janela e a bandeja.
pub fn icone_rgba() -> (Vec<u8>, u32) {
    (crate::icone::desenhar(64), 64)
}

/// Arquivo onde a primeira instancia anota a porta em uso (quando nao e a preferida).
fn arquivo_porta() -> std::path::PathBuf {
    std::env::temp_dir().join("monitor-precos-porta.txt")
}

/// Avisa a instancia ja aberta para aparecer: porta anotada primeiro, depois a preferida.
fn pedir_para_mostrar() {
    let anotada = std::fs::read_to_string(arquivo_porta())
        .ok()
        .and_then(|t| t.trim().parse::<u16>().ok());
    for porta in anotada.into_iter().chain([PORTA_UNICA]) {
        if let Ok(mut s) =
            TcpStream::connect_timeout(&([127, 0, 0, 1], porta).into(), Duration::from_secs(2))
            && s.write_all(PEDIDO_MOSTRAR).is_ok()
        {
            return;
        }
    }
}

/// Porta para ouvir a segunda instancia: a preferida; se outro programa a usa, uma porta
/// livre qualquer, anotada em `arquivo_porta()`. None = nenhuma (o app abre assim mesmo).
#[cfg_attr(not(windows), allow(dead_code))]
fn ouvir_porta() -> Option<TcpListener> {
    if let Ok(l) = TcpListener::bind(("127.0.0.1", PORTA_UNICA)) {
        let _ = std::fs::remove_file(arquivo_porta());
        return Some(l);
    }
    let l = TcpListener::bind(("127.0.0.1", 0)).ok()?;
    let porta = l.local_addr().ok()?.port();
    let _ = std::fs::write(arquivo_porta(), porta.to_string());
    Some(l)
}

/// Resultado da checagem de instancia unica.
pub enum Instancia {
    /// Somos a primeira; o listener (se houver) recebe os pedidos "mostrar".
    Primeira(Option<TcpListener>),
    /// Ja havia uma (e ela foi avisada para aparecer).
    JaAberta,
}

/// Quem decide se ja ha uma instancia e um mutex nomeado do Windows (nao depende de porta);
/// a porta so leva o pedido "mostrar". Fora do Windows, a propria porta decide.
pub fn instancia_unica() -> Instancia {
    #[cfg(windows)]
    {
        if win::ja_aberta() {
            pedir_para_mostrar();
            return Instancia::JaAberta;
        }
        Instancia::Primeira(ouvir_porta())
    }
    #[cfg(not(windows))]
    {
        match TcpListener::bind(("127.0.0.1", PORTA_UNICA)) {
            Ok(l) => Instancia::Primeira(Some(l)),
            Err(_) => {
                pedir_para_mostrar();
                Instancia::JaAberta
            }
        }
    }
}

/// Atende os pedidos "mostrar" de outras instancias.
pub fn ouvir_instancias(l: TcpListener, ao_mostrar: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut s = s;
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let mut b = [0u8; 16];
            if let Ok(n) = s.read(&mut b)
                && &b[..n] == PEDIDO_MOSTRAR
            {
                ao_mostrar();
            }
        }
    });
}

/// Janela nativa (HWND como numero, para passar entre threads).
#[derive(Debug, Clone, Copy, Default)]
pub struct Janela(pub isize);

#[cfg(windows)]
mod win {
    use super::{ARG_BANDEJA, Janela, NOME_RUN};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWMAXIMIZED, SetForegroundWindow, ShowWindow,
    };
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    /// Cria o mutex nomeado da sessao; true se ele ja existia (outra instancia aberta).
    /// O handle fica aberto ate o processo sair, quando o Windows o libera.
    pub fn ja_aberta() -> bool {
        use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
        use windows_sys::Win32::System::Threading::CreateMutexW;
        let nome = largo(&format!("Local\\{}", super::AUMID));
        // SAFETY: nome termina em zero e vive durante a chamada; sem atributos de seguranca.
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, nome.as_ptr());
            !h.is_null() && GetLastError() == ERROR_ALREADY_EXISTS
        }
    }

    /// O app esta aberto em outro processo? (so consulta o mutex, nao cria)
    pub fn app_aberto() -> bool {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::OpenMutexW;
        const SYNCHRONIZE: u32 = 0x0010_0000;
        let nome = largo(&format!("Local\\{}", super::AUMID));
        // SAFETY: nome termina em zero e vive durante a chamada; o handle e fechado aqui
        unsafe {
            let h = OpenMutexW(SYNCHRONIZE, 0, nome.as_ptr());
            if h.is_null() {
                return false;
            }
            CloseHandle(h);
            true
        }
    }

    /// Caixa de mensagem de erro (para quando a janela do app nao existe).
    pub fn mensagem(titulo: &str, texto: &str) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        let (t, m) = (largo(titulo), largo(texto));
        // SAFETY: textos terminados em zero, validos durante a chamada; sem janela dona
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                m.as_ptr(),
                t.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }

    pub fn janela(cc: &eframe::CreationContext<'_>) -> Janela {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match cc.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => Janela(h.hwnd.get()),
            _ => Janela(0),
        }
    }

    pub fn mostrar(j: Janela) {
        if j.0 != 0 {
            let h = j.0 as *mut core::ffi::c_void;
            let max = super::MAXIMIZAR_AO_MOSTRAR.swap(false, std::sync::atomic::Ordering::SeqCst);
            // SAFETY: HWND da nossa propria janela, valido enquanto o app roda
            unsafe {
                if max {
                    ShowWindow(h, SW_SHOWMAXIMIZED);
                } else {
                    ShowWindow(h, SW_SHOW);
                    ShowWindow(h, SW_RESTORE);
                }
                SetForegroundWindow(h);
            }
        }
    }

    /// A janela esta a mostra? (false = escondida na bandeja)
    pub fn visivel(j: Janela) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
        // SAFETY: so consulta; handle invalido devolve 0
        j.0 == 0 || unsafe { IsWindowVisible(j.0 as *mut core::ffi::c_void) } != 0
    }

    pub fn esconder(j: Janela) {
        if j.0 != 0 {
            // SAFETY: idem
            unsafe {
                ShowWindow(j.0 as *mut core::ffi::c_void, SW_HIDE);
            }
        }
    }

    /// Notificacao do Windows, com um botao opcional abaixo do texto. `ao_clicar` recebe
    /// true quando o clique foi no botao e false quando foi na propria notificacao.
    pub fn notificar(
        titulo: &str,
        texto: &str,
        botao: Option<&str>,
        ao_clicar: impl Fn(bool) + Send + 'static,
    ) -> Result<(), String> {
        use tauri_winrt_notification::Toast;
        // instalado: identidade do atalho do Iniciar (nome e icone do app na notificacao)
        let id = if crate::banco::instalado() {
            super::AUMID
        } else {
            Toast::POWERSHELL_APP_ID
        };
        const BOTAO: &str = "botao";
        let mut t = Toast::new(id).title(titulo).text1(texto);
        if let Some(b) = botao {
            t = t.add_button(b, BOTAO);
        }
        t.on_activated(move |acao| {
            ao_clicar(acao.as_deref() == Some(BOTAO));
            Ok(())
        })
        .show()
        .map_err(|e| e.to_string())
    }

    /// Teclado ou mouse usado nos ultimos 5 minutos. Se o Windows nao responder, true.
    pub fn usuario_presente() -> bool {
        use windows_sys::Win32::System::SystemInformation::GetTickCount;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
        let mut i = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: estrutura local com o tamanho preenchido, valida durante a chamada
        if unsafe { GetLastInputInfo(&mut i) } == 0 {
            return true;
        }
        // SAFETY: so consulta. O contador de 32 bits da a volta a cada 49 dias
        let parado = unsafe { GetTickCount() }.wrapping_sub(i.dwTime);
        parado < super::OCIOSO_MS
    }

    /// Instalado: o processo usa a mesma identidade do atalho (agrupa na barra de tarefas).
    pub fn definir_identidade() {
        if crate::banco::instalado() {
            let w: Vec<u16> = super::AUMID.encode_utf16().chain([0]).collect();
            // SAFETY: texto terminado em zero, valido durante a chamada
            unsafe {
                windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(w.as_ptr());
            }
        }
    }

    pub fn abrir_pasta(p: &std::path::Path) {
        let _ = std::process::Command::new("explorer").arg(p).spawn();
    }

    /// Abre um endereco no navegador padrao.
    pub fn abrir_url(u: &str) {
        // so http(s): o url.dll abriria tambem arquivos e programas
        let Some(u) = nucleo::hit::url_http(u) else {
            return;
        };
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &u])
            .spawn();
    }

    fn largo(t: &str) -> Vec<u16> {
        t.encode_utf16().chain([0]).collect()
    }

    /// Caixa "Abrir" ou "Salvar como" do Windows. `filtro`: pares (descricao, "*.a;*.b").
    pub fn escolher_arquivo(
        j: Janela,
        salvar: bool,
        titulo: &str,
        filtro: &[(&str, &str)],
        nome_inicial: &str,
        pasta_inicial: Option<&std::path::Path>,
    ) -> Option<std::path::PathBuf> {
        use windows_sys::Win32::UI::Controls::Dialogs::{
            GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
            OFN_PATHMUSTEXIST, OPENFILENAMEW,
        };
        let mut f: Vec<u16> = Vec::new();
        for (d, e) in filtro {
            f.extend(largo(d));
            f.extend(largo(e));
        }
        f.push(0);
        let mut buf = vec![0u16; 1024];
        for (i, c) in nome_inicial.encode_utf16().take(1000).enumerate() {
            buf[i] = c;
        }
        let tit = largo(titulo);
        let pasta = pasta_inicial.map(|p| largo(&p.display().to_string()));
        let ext = filtro
            .first()
            .and_then(|(_, e)| e.split(';').next())
            .map(|e| largo(e.trim_start_matches("*.")));
        let mut o = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: j.0 as *mut core::ffi::c_void,
            lpstrFilter: f.as_ptr(),
            nFilterIndex: 1,
            lpstrFile: buf.as_mut_ptr(),
            nMaxFile: buf.len() as u32,
            lpstrTitle: tit.as_ptr(),
            lpstrInitialDir: pasta.as_ref().map_or(core::ptr::null(), |p| p.as_ptr()),
            lpstrDefExt: ext.as_ref().map_or(core::ptr::null(), |e| e.as_ptr()),
            Flags: OFN_NOCHANGEDIR
                | OFN_PATHMUSTEXIST
                | if salvar {
                    // sem pergunta de sobrescrever: a exportacao nunca grava por cima
                    0
                } else {
                    OFN_FILEMUSTEXIST
                },
            ..Default::default()
        };
        // SAFETY: todos os buffers vivem ate o fim da chamada; a caixa e modal
        let ok = unsafe {
            if salvar {
                GetSaveFileNameW(&mut o)
            } else {
                GetOpenFileNameW(&mut o)
            }
        };
        if ok == 0 {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(std::path::PathBuf::from(String::from_utf16_lossy(
            &buf[..n],
        )))
    }

    /// O retangulo (x, y, largura, altura em pixels) cai em algum monitor ligado?
    pub fn cabe_na_tela(x: i32, y: i32, w: i32, h: i32) -> bool {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
        // basta a barra de titulo estar visivel
        let r = RECT {
            left: x + 40,
            top: y,
            right: x + w.max(80) - 40,
            bottom: y + h.clamp(1, 30),
        };
        // SAFETY: RECT local valido durante a chamada
        !unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONULL) }.is_null()
    }

    /// Ligado de verdade: a chave existe e aponta para este .exe.
    pub fn inicia_com_windows() -> bool {
        let v = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN, KEY_READ)
            .and_then(|k| k.get_value::<String, _>(NOME_RUN));
        match (v, std::env::current_exe()) {
            (Ok(v), Ok(exe)) => v
                .to_lowercase()
                .contains(&exe.display().to_string().to_lowercase()),
            _ => false,
        }
    }

    pub fn definir_inicio(ligado: bool) -> Result<(), String> {
        let k = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN, KEY_READ | KEY_WRITE)
            .map_err(|e| format!("registro do Windows: {e}"))?;
        if ligado {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            k.set_value(NOME_RUN, &format!("\"{}\" {ARG_BANDEJA}", exe.display()))
                .map_err(|e| format!("registro do Windows: {e}"))
        } else {
            match k.delete_value(NOME_RUN) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    Err(format!("registro do Windows: {e}"))
                }
                _ => Ok(()),
            }
        }
    }
}

#[cfg(not(windows))]
mod win {
    use super::Janela;
    pub fn janela(_: &eframe::CreationContext<'_>) -> Janela {
        Janela(0)
    }
    pub fn mostrar(_: Janela) {}
    pub fn esconder(_: Janela) {}
    pub fn visivel(_: Janela) -> bool {
        true
    }
    pub fn notificar(
        titulo: &str,
        texto: &str,
        _: Option<&str>,
        _: impl Fn(bool) + Send + 'static,
    ) -> Result<(), String> {
        eprintln!("[aviso] {titulo}: {texto}");
        Ok(())
    }
    pub fn usuario_presente() -> bool {
        true
    }
    pub fn app_aberto() -> bool {
        false
    }
    pub fn mensagem(titulo: &str, texto: &str) {
        eprintln!("{titulo}: {texto}");
    }
    pub fn inicia_com_windows() -> bool {
        false
    }
    pub fn escolher_arquivo(
        _: Janela,
        _: bool,
        _: &str,
        _: &[(&str, &str)],
        nome_inicial: &str,
        pasta_inicial: Option<&std::path::Path>,
    ) -> Option<std::path::PathBuf> {
        // sem caixa de dialogo fora do Windows: grava direto na pasta sugerida
        Some(pasta_inicial?.join(nome_inicial))
    }
    pub fn cabe_na_tela(_: i32, _: i32, _: i32, _: i32) -> bool {
        true
    }
    pub fn definir_identidade() {}
    pub fn abrir_pasta(p: &std::path::Path) {
        let _ = std::process::Command::new("xdg-open").arg(p).spawn();
    }
    pub fn abrir_url(u: &str) {
        let _ = std::process::Command::new("xdg-open").arg(u).spawn();
    }
    pub fn definir_inicio(_: bool) -> Result<(), String> {
        Err("só no Windows".into())
    }
}

/// Avisos pausados ate (unix); 0 = ligados; i64::MAX = ate religar.
pub static PAUSA_ATE: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// Sem teclado nem mouse por este tempo: ninguem no computador.
#[cfg(windows)]
const OCIOSO_MS: u32 = 5 * 60 * 1000;

pub fn pausado(agora: i64) -> bool {
    let p = PAUSA_ATE.load(std::sync::atomic::Ordering::SeqCst);
    p > 0 && agora < p
}

/// Iniciou na bandeja com a janela maximizada: maximiza so quando for mostrada
/// (maximizar uma janela escondida faz ela aparecer).
pub static MAXIMIZAR_AO_MOSTRAR: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub use win::{
    abrir_pasta, abrir_url, app_aberto, cabe_na_tela, definir_identidade, definir_inicio,
    escolher_arquivo, esconder, inicia_com_windows, janela, mensagem, mostrar, notificar,
    usuario_presente, visivel,
};

/// Pasta Downloads do usuario (sugestao para exportar).
pub fn pasta_downloads() -> Option<std::path::PathBuf> {
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    let d = std::path::PathBuf::from(casa).join("Downloads");
    d.is_dir().then_some(d)
}

/// O que a bandeja pede. Pausar(None) = ate religar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemBandeja {
    Abrir,
    Checar,
    Pausar(Option<i64>),
    Ligar,
    Sair,
}

/// Opcoes do submenu "Pausar avisos" (horas; None = ate religar).
pub const PAUSAS: [(Option<i64>, &str); 5] = [
    (Some(1), "1 h"),
    (Some(3), "3 h"),
    (Some(6), "6 h"),
    (Some(12), "12 h"),
    (None, "Até religar"),
];

/// Id de texto de cada item do menu e o caminho de volta.
pub fn id_item(i: ItemBandeja) -> String {
    match i {
        ItemBandeja::Abrir => "abrir".into(),
        ItemBandeja::Checar => "checar".into(),
        ItemBandeja::Pausar(Some(h)) => format!("pausar:{h}"),
        ItemBandeja::Pausar(None) => "pausar:sempre".into(),
        ItemBandeja::Ligar => "ligar".into(),
        ItemBandeja::Sair => "sair".into(),
    }
}

pub fn item_do_id(id: &str) -> Option<ItemBandeja> {
    Some(match id {
        "abrir" => ItemBandeja::Abrir,
        "checar" => ItemBandeja::Checar,
        "ligar" => ItemBandeja::Ligar,
        "sair" => ItemBandeja::Sair,
        "pausar:sempre" => ItemBandeja::Pausar(None),
        _ => ItemBandeja::Pausar(Some(id.strip_prefix("pausar:")?.parse().ok()?)),
    })
}

#[cfg(windows)]
pub struct Bandeja {
    icone: tray_icon::TrayIcon,
}

#[cfg(windows)]
thread_local! {
    /// O icone e o estado do menu montado (pausado ou nao), na thread da janela.
    static ICONE: std::cell::RefCell<Option<(tray_icon::TrayIcon, bool)>> =
        const { std::cell::RefCell::new(None) };
}

/// Remonta o menu se o estado da pausa mudou. Chamado na thread da janela, inclusive
/// quando o mouse passa sobre o icone (a janela escondida nao redesenha).
#[cfg(windows)]
fn atualizar_menu() {
    let p = pausado(chrono::Local::now().timestamp());
    ICONE.with(|c| {
        if let Some((icone, montado)) = c.borrow_mut().as_mut()
            && *montado != p
            && let Ok(m) = montar_menu(p)
        {
            icone.set_menu(Some(Box::new(m)));
            *montado = p;
        }
    });
}

#[cfg(windows)]
fn montar_menu(pausado: bool) -> Result<tray_icon::menu::Menu, String> {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
    let e = |e: tray_icon::menu::Error| e.to_string();
    let menu = Menu::new();
    for (i, t) in [
        (ItemBandeja::Abrir, "Abrir"),
        (ItemBandeja::Checar, "Checar agora"),
    ] {
        menu.append(&MenuItem::with_id(id_item(i), t, true, None))
            .map_err(e)?;
    }
    menu.append(&PredefinedMenuItem::separator()).map_err(e)?;
    if pausado {
        let i = ItemBandeja::Ligar;
        menu.append(&MenuItem::with_id(id_item(i), "Ligar avisos", true, None))
            .map_err(e)?;
    } else {
        let sub = Submenu::new("Pausar avisos", true);
        for (h, t) in PAUSAS {
            let i = ItemBandeja::Pausar(h);
            sub.append(&MenuItem::with_id(id_item(i), t, true, None))
                .map_err(e)?;
        }
        menu.append(&sub).map_err(e)?;
    }
    menu.append(&PredefinedMenuItem::separator()).map_err(e)?;
    menu.append(&MenuItem::with_id(
        id_item(ItemBandeja::Sair),
        "Sair",
        true,
        None,
    ))
    .map_err(e)?;
    Ok(menu)
}

#[cfg(windows)]
impl Bandeja {
    /// Cria o icone (na thread da janela). `ao_item` roda em outra thread.
    /// Clique esquerdo abre a janela; o direito mostra o menu.
    pub fn criar(ao_item: impl Fn(ItemBandeja) + Send + Sync + 'static) -> Result<Bandeja, String> {
        use std::sync::Arc;
        use tray_icon::menu::MenuEvent;
        use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
        let (rgba, n) = icone_rgba();
        let icone = TrayIconBuilder::new()
            .with_menu(Box::new(montar_menu(false)?))
            .with_menu_on_left_click(false)
            .with_tooltip("Monitor de Preços")
            .with_icon(Icon::from_rgba(rgba, n, n).map_err(|e| e.to_string())?)
            .build()
            .map_err(|e| e.to_string())?;
        let ao_item = Arc::new(ao_item);
        let a2 = ao_item.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
            if let Some(i) = item_do_id(e.id.as_ref()) {
                ao_item(i);
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| match e {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => a2(ItemBandeja::Abrir),
            // antes do clique direito (que abre o menu) o mouse entra e anda sobre o icone
            TrayIconEvent::Enter { .. }
            | TrayIconEvent::Move { .. }
            | TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Down,
                ..
            } => atualizar_menu(),
            _ => {}
        }));
        ICONE.with(|c| *c.borrow_mut() = Some((icone.clone(), false)));
        atualizar_menu();
        Ok(Bandeja { icone })
    }

    pub fn dica(&self, t: &str) {
        let _ = self.icone.set_tooltip(Some(t));
    }

    /// Troca o menu conforme a pausa: "Ligar avisos" ou o submenu de pausa.
    pub fn atualizar(&self) {
        atualizar_menu();
    }
}

#[cfg(not(windows))]
pub struct Bandeja;

#[cfg(not(windows))]
impl Bandeja {
    pub fn criar(_: impl Fn(ItemBandeja) + Send + Sync + 'static) -> Result<Bandeja, String> {
        Err("bandeja só no Windows".into())
    }
    pub fn dica(&self, _: &str) {}
    pub fn atualizar(&self) {}
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ids_do_menu_vao_e_voltam() {
        let mut todos = vec![
            ItemBandeja::Abrir,
            ItemBandeja::Checar,
            ItemBandeja::Ligar,
            ItemBandeja::Sair,
        ];
        todos.extend(PAUSAS.iter().map(|(h, _)| ItemBandeja::Pausar(*h)));
        for i in todos {
            assert_eq!(item_do_id(&id_item(i)), Some(i));
        }
        assert_eq!(item_do_id("pausar:x"), None);
        assert_eq!(item_do_id("outro"), None);
    }

    #[test]
    fn icone_tem_azul_branco_e_transparente() {
        let (v, n) = icone_rgba();
        assert_eq!(v.len() as u32, n * n * 4);
        let px = |x: u32, y: u32| &v[((y * n + x) * 4) as usize..][..4];
        assert_eq!(px(0, 0)[3], 0, "canto transparente");
        assert!(v.chunks(4).any(|p| p == [255, 255, 255, 255]));
        assert!(v.chunks(4).any(|p| p == [0x14, 0x47, 0xE6, 255]));
    }
}
