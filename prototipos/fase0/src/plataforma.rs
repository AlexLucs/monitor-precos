//! Tudo que e especifico do Windows: bandeja, aviso, registro, instancia unica,
//! mostrar a janela e medir CPU e memoria. Fora do Windows, versoes vazias
//! (so para compilar e testar a logica no Linux).

pub const ID_APP: &str = "MonitorPrecos.Fase0";
pub const NOME_APP: &str = "Monitor de Preços (teste)";
pub const VALOR_RUN: &str = "MonitorPrecosFase0";
pub const ARG_BANDEJA: &str = "--bandeja";

/// Medida do processo: tempo total de CPU (em 100 ns) e memoria em uso (bytes).
#[derive(Debug, Clone, Copy, Default)]
pub struct Medida {
    pub cpu_100ns: u64,
    pub memoria: u64,
}

pub enum Instancia {
    Primeira,
    /// Ja havia outra; ela foi avisada para mostrar a janela.
    JaExiste,
}

#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
pub use outro::*;

#[cfg(windows)]
mod win {
    use super::*;
    use crate::sinal::{self, Pedido, Tela};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, FILETIME, GetLastError, HANDLE, HWND,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, GetCurrentProcess, GetProcessTimes,
        INFINITE, OpenEventW, SetEvent, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    static JANELA: AtomicUsize = AtomicUsize::new(0);

    const CHAVE_RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NOME_MUTEX: &str = r"Local\MonitorPrecosFase0.Instancia";
    const NOME_EVENTO: &str = r"Local\MonitorPrecosFase0.Mostrar";

    fn chave_aumid() -> String {
        format!(r"Software\Classes\AppUserModelId\{ID_APP}")
    }

    fn largo(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn guardar_janela(hwnd: isize) {
        JANELA.store(hwnd as usize, Ordering::SeqCst);
    }

    /// Mostra a janela direto pelo Win32 (funciona mesmo sem o egui desenhar).
    pub fn mostrar_janela_nativa() {
        let h = JANELA.load(Ordering::SeqCst);
        if h == 0 {
            return;
        }
        let hwnd = h as HWND;
        // SAFETY: hwnd veio do raw-window-handle da janela, que vive ate o fim do programa;
        // as funcoes aceitam qualquer valor e apenas falham se a janela nao existir.
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            } else {
                ShowWindow(hwnd, SW_SHOW);
            }
            SetForegroundWindow(hwnd);
        }
    }

    pub fn instancia_unica() -> Instancia {
        let nome_mutex = largo(NOME_MUTEX);
        let nome_evento = largo(NOME_EVENTO);
        // SAFETY: nomes terminados em zero; ponteiros nulos para atributos padrao.
        unsafe {
            let mutex = CreateMutexW(std::ptr::null(), 0, nome_mutex.as_ptr());
            if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
                let ev = OpenEventW(EVENT_MODIFY_STATE, 0, nome_evento.as_ptr());
                if !ev.is_null() {
                    SetEvent(ev);
                    CloseHandle(ev);
                }
                CloseHandle(mutex);
                return Instancia::JaExiste;
            }
            // O mutex fica aberto ate o processo terminar (de proposito).
            let ev: HANDLE = CreateEventW(std::ptr::null(), 0, 0, nome_evento.as_ptr());
            if !ev.is_null() {
                let ev_num = ev as usize;
                let _ = std::thread::Builder::new()
                    .name("segunda-instancia".into())
                    .spawn(move || {
                        loop {
                            // SAFETY: o evento nunca e fechado enquanto o processo vive.
                            let r = WaitForSingleObject(ev_num as HANDLE, INFINITE);
                            if r != 0 {
                                break;
                            }
                            sinal::pedir(Pedido::Mostrar(None));
                        }
                    });
            }
        }
        Instancia::Primeira
    }

    pub fn medir() -> Option<Medida> {
        // SAFETY: estruturas zeradas e do tamanho certo; GetCurrentProcess e um pseudo-handle.
        unsafe {
            let proc = GetCurrentProcess();
            let mut c: FILETIME = std::mem::zeroed();
            let mut s: FILETIME = std::mem::zeroed();
            let mut k: FILETIME = std::mem::zeroed();
            let mut u: FILETIME = std::mem::zeroed();
            if GetProcessTimes(proc, &mut c, &mut s, &mut k, &mut u) == 0 {
                return None;
            }
            let ft = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
            let mut mem: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            let cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            let memoria = if K32GetProcessMemoryInfo(proc, &mut mem, cb) != 0 {
                mem.WorkingSetSize as u64
            } else {
                0
            };
            Some(Medida {
                cpu_100ns: ft(k) + ft(u),
                memoria,
            })
        }
    }

    // ---------- Registro ----------

    fn exe() -> Result<String, String> {
        std::env::current_exe()
            .map(|p| p.display().to_string())
            .map_err(|e| format!("caminho do .exe: {e}"))
    }

    /// Registra o identificador do app em HKCU (sem administrador).
    pub fn registrar_id_app() -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (k, _) = hkcu
            .create_subkey(chave_aumid())
            .map_err(|e| format!("criar chave do identificador: {e}"))?;
        k.set_value("DisplayName", &NOME_APP)
            .map_err(|e| format!("gravar DisplayName: {e}"))?;
        let icone = crate::icone::caminho_png();
        if icone.exists() {
            k.set_value("IconUri", &icone.display().to_string())
                .map_err(|e| format!("gravar IconUri: {e}"))?;
        }
        Ok(())
    }

    pub fn id_app_registrado() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(chave_aumid())
            .is_ok()
    }

    pub fn definir_inicio_windows(ligar: bool) -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (k, _) = hkcu
            .create_subkey(CHAVE_RUN)
            .map_err(|e| format!("abrir chave Run: {e}"))?;
        if ligar {
            let cmd = format!("\"{}\" {ARG_BANDEJA}", exe()?);
            k.set_value(VALOR_RUN, &cmd)
                .map_err(|e| format!("gravar em Run: {e}"))
        } else {
            match k.delete_value(VALOR_RUN) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("apagar de Run: {e}")),
            }
        }
    }

    /// Valor atual em Run, se houver.
    pub fn inicio_windows_atual() -> Option<String> {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(CHAVE_RUN)
            .ok()?
            .get_value::<String, _>(VALOR_RUN)
            .ok()
    }

    /// Desfaz tudo que a fase 0 gravou fora da pasta: Run e identificador.
    pub fn remover_registros() -> Result<(), String> {
        definir_inicio_windows(false)?;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        match hkcu.delete_subkey_all(chave_aumid()) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("apagar identificador: {e}")),
        }
    }

    // ---------- Aviso ----------

    /// Envia um aviso do Windows; clicar nele abre a janela na tela do grafico.
    pub fn enviar_aviso(titulo: &str, texto: &str, id_proprio: bool) -> Result<(), String> {
        use tauri_winrt_notification::Toast;
        let id = if id_proprio {
            ID_APP
        } else {
            Toast::POWERSHELL_APP_ID
        };
        Toast::new(id)
            .title(titulo)
            .text1(texto)
            .on_activated(|_| {
                crate::motor::registrar("Aviso clicado: abrindo a janela no gráfico");
                sinal::pedir(Pedido::Mostrar(Some(Tela::Grafico)));
                Ok(())
            })
            .show()
            .map_err(|e| format!("{e:?}"))
    }

    // ---------- Bandeja ----------

    pub struct Bandeja {
        _icone: tray_icon::TrayIcon,
    }

    pub fn criar_bandeja() -> Result<Bandeja, String> {
        use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
        use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

        let menu = Menu::new();
        let abrir = MenuItem::with_id("abrir", "Abrir", true, None);
        let aviso = MenuItem::with_id("aviso", "Enviar aviso de teste", true, None);
        let sair = MenuItem::with_id("sair", "Sair", true, None);
        menu.append_items(&[&abrir, &aviso, &PredefinedMenuItem::separator(), &sair])
            .map_err(|e| format!("menu: {e}"))?;

        let (rgba, lado) = crate::icone::rgba(32);
        let icone =
            tray_icon::Icon::from_rgba(rgba, lado, lado).map_err(|e| format!("ícone: {e}"))?;

        TrayIconEvent::set_event_handler(Some(|ev: TrayIconEvent| match ev {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
            | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => sinal::pedir(Pedido::Mostrar(None)),
            _ => {}
        }));
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(|ev: MenuEvent| {
            match ev.id().as_ref() {
                "abrir" => sinal::pedir(Pedido::Mostrar(None)),
                "aviso" => sinal::pedir(Pedido::AvisoTeste),
                "sair" => sinal::pedir(Pedido::Sair),
                _ => {}
            }
        })));

        let icone = TrayIconBuilder::new()
            .with_tooltip(NOME_APP)
            .with_icon(icone)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| format!("bandeja: {e}"))?;
        Ok(Bandeja { _icone: icone })
    }
}

#[cfg(not(windows))]
mod outro {
    use super::*;

    const SO_WINDOWS: &str = "disponível só no Windows";

    pub fn guardar_janela(_hwnd: isize) {}
    pub fn mostrar_janela_nativa() {}
    pub fn instancia_unica() -> Instancia {
        Instancia::Primeira
    }
    pub fn medir() -> Option<Medida> {
        None
    }
    pub fn registrar_id_app() -> Result<(), String> {
        Err(SO_WINDOWS.into())
    }
    pub fn id_app_registrado() -> bool {
        false
    }
    pub fn definir_inicio_windows(_ligar: bool) -> Result<(), String> {
        Err(SO_WINDOWS.into())
    }
    pub fn inicio_windows_atual() -> Option<String> {
        None
    }
    pub fn remover_registros() -> Result<(), String> {
        Err(SO_WINDOWS.into())
    }
    pub fn enviar_aviso(_titulo: &str, _texto: &str, _id_proprio: bool) -> Result<(), String> {
        Err(SO_WINDOWS.into())
    }
    pub struct Bandeja;
    pub fn criar_bandeja() -> Result<Bandeja, String> {
        Err(SO_WINDOWS.into())
    }
}
