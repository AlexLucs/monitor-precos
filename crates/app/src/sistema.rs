//! Fase 5: o que depende do Windows (bandeja, notificacao, iniciar com o Windows,
//! mostrar/esconder a janela). Fora do Windows tudo vira "nao faz nada", para o
//! cargo test e as capturas de tela no Linux.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

/// Porta local para garantir uma instancia so: a segunda pede para a primeira aparecer.
const PORTA_UNICA: u16 = 47_613;
#[cfg_attr(not(windows), allow(dead_code))]
const NOME_RUN: &str = "MonitorPrecos";
pub const ARG_BANDEJA: &str = "--bandeja";
/// Identidade do app no Windows (a mesma gravada no atalho pelo instalador).
pub const AUMID: &str = "AlexLucs.MonitorPrecos";

/// Icone n x n (RGBA) para a janela e a bandeja.
pub fn icone_rgba() -> (Vec<u8>, u32) {
    (crate::icone::desenhar(64), 64)
}

/// Tenta ser a unica instancia. Some(listener) = somos a primeira; None = ja havia uma
/// (e ela foi avisada para aparecer).
pub fn instancia_unica() -> Option<TcpListener> {
    match TcpListener::bind(("127.0.0.1", PORTA_UNICA)) {
        Ok(l) => Some(l),
        Err(_) => {
            if let Ok(mut s) = TcpStream::connect_timeout(
                &([127, 0, 0, 1], PORTA_UNICA).into(),
                Duration::from_secs(2),
            ) {
                let _ = s.write_all(b"mostrar");
            }
            None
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
                && &b[..n] == b"mostrar"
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
        SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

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
            // SAFETY: HWND da nossa propria janela, valido enquanto o app roda
            unsafe {
                ShowWindow(h, SW_SHOW);
                ShowWindow(h, SW_RESTORE);
                SetForegroundWindow(h);
            }
        }
    }

    pub fn esconder(j: Janela) {
        if j.0 != 0 {
            // SAFETY: idem
            unsafe {
                ShowWindow(j.0 as *mut core::ffi::c_void, SW_HIDE);
            }
        }
    }

    pub fn notificar(titulo: &str, texto: &str, ao_clicar: impl Fn() + Send + 'static) {
        use tauri_winrt_notification::Toast;
        // instalado: identidade do atalho do Iniciar (nome e icone do app na notificacao)
        let id = if crate::banco::instalado() {
            super::AUMID
        } else {
            Toast::POWERSHELL_APP_ID
        };
        let _ = Toast::new(id)
            .title(titulo)
            .text1(texto)
            .on_activated(move |_| {
                ao_clicar();
                Ok(())
            })
            .show();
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

    pub fn inicia_com_windows() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN, KEY_READ)
            .and_then(|k| k.get_value::<String, _>(NOME_RUN))
            .is_ok()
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
    pub fn notificar(titulo: &str, texto: &str, _: impl Fn() + Send + 'static) {
        eprintln!("[aviso] {titulo}: {texto}");
    }
    pub fn inicia_com_windows() -> bool {
        false
    }
    pub fn definir_identidade() {}
    pub fn abrir_pasta(p: &std::path::Path) {
        let _ = std::process::Command::new("xdg-open").arg(p).spawn();
    }
    pub fn definir_inicio(_: bool) -> Result<(), String> {
        Err("só no Windows".into())
    }
}

pub use win::{
    abrir_pasta, definir_identidade, definir_inicio, esconder, inicia_com_windows, janela, mostrar,
    notificar,
};

/// Itens do menu da bandeja.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemBandeja {
    Abrir,
    Checar,
    Pausar,
    Sair,
}

#[cfg(windows)]
pub struct Bandeja {
    icone: tray_icon::TrayIcon,
}

#[cfg(windows)]
impl Bandeja {
    /// Cria o icone (na thread da janela). `ao_item` roda em outra thread.
    pub fn criar(ao_item: impl Fn(ItemBandeja) + Send + Sync + 'static) -> Result<Bandeja, String> {
        use std::sync::Arc;
        use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
        use tray_icon::{Icon, MouseButton, TrayIconBuilder, TrayIconEvent};
        let menu = Menu::new();
        let itens = [
            (MenuItem::new("Abrir", true, None), ItemBandeja::Abrir),
            (
                MenuItem::new("Checar agora", true, None),
                ItemBandeja::Checar,
            ),
            (
                MenuItem::new("Pausar avisos por 1 h", true, None),
                ItemBandeja::Pausar,
            ),
        ];
        for (m, _) in &itens {
            menu.append(m).map_err(|e| e.to_string())?;
        }
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| e.to_string())?;
        let sair = MenuItem::new("Sair", true, None);
        menu.append(&sair).map_err(|e| e.to_string())?;
        let mut ids: Vec<(tray_icon::menu::MenuId, ItemBandeja)> =
            itens.iter().map(|(m, i)| (m.id().clone(), *i)).collect();
        ids.push((sair.id().clone(), ItemBandeja::Sair));
        let (rgba, n) = icone_rgba();
        let icone = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Monitor de Preços")
            .with_icon(Icon::from_rgba(rgba, n, n).map_err(|e| e.to_string())?)
            .build()
            .map_err(|e| e.to_string())?;
        let ao_item = Arc::new(ao_item);
        let a2 = ao_item.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
            if let Some((_, i)) = ids.iter().find(|(id, _)| *id == e.id) {
                ao_item(*i);
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = e
            {
                a2(ItemBandeja::Abrir);
            }
        }));
        Ok(Bandeja { icone })
    }

    pub fn dica(&self, t: &str) {
        let _ = self.icone.set_tooltip(Some(t));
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
}

#[cfg(test)]
mod testes {
    use super::*;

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
