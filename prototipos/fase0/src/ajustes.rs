//! Ajustes da fase 0, num arquivo texto "chave=valor" ao lado do .exe.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ajustes {
    pub iniciar_com_windows: bool,
    pub fechar_para_bandeja: bool,
    pub minimizar_para_bandeja: bool,
    pub motor_ligado: bool,
    pub intervalo_motor_s: u64,
    pub avisar_no_motor: bool,
    /// true = identificador proprio registrado em HKCU; false = o do PowerShell (referencia)
    pub id_proprio: bool,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            iniciar_com_windows: true,
            fechar_para_bandeja: true,
            minimizar_para_bandeja: true,
            motor_ligado: true,
            intervalo_motor_s: 60,
            avisar_no_motor: true,
            id_proprio: true,
        }
    }
}

pub const INTERVALO_MIN_S: u64 = 10;
pub const INTERVALO_MAX_S: u64 = 3600;

fn booleano(v: &str) -> Option<bool> {
    match v.trim() {
        "1" | "sim" | "true" => Some(true),
        "0" | "nao" | "false" => Some(false),
        _ => None,
    }
}

impl Ajustes {
    /// Le o texto; chaves desconhecidas ou valores invalidos ficam no padrao.
    pub fn de_texto(texto: &str) -> Self {
        let mut a = Self::default();
        for linha in texto.lines() {
            let Some((chave, valor)) = linha.split_once('=') else {
                continue;
            };
            let valor = valor.trim();
            match chave.trim() {
                "iniciar_com_windows" => {
                    a.iniciar_com_windows = booleano(valor).unwrap_or(a.iniciar_com_windows)
                }
                "fechar_para_bandeja" => {
                    a.fechar_para_bandeja = booleano(valor).unwrap_or(a.fechar_para_bandeja)
                }
                "minimizar_para_bandeja" => {
                    a.minimizar_para_bandeja = booleano(valor).unwrap_or(a.minimizar_para_bandeja)
                }
                "motor_ligado" => a.motor_ligado = booleano(valor).unwrap_or(a.motor_ligado),
                "avisar_no_motor" => {
                    a.avisar_no_motor = booleano(valor).unwrap_or(a.avisar_no_motor)
                }
                "id_proprio" => a.id_proprio = booleano(valor).unwrap_or(a.id_proprio),
                "intervalo_motor_s" => {
                    if let Ok(n) = valor.parse::<u64>() {
                        a.intervalo_motor_s = n.clamp(INTERVALO_MIN_S, INTERVALO_MAX_S);
                    }
                }
                _ => {}
            }
        }
        a
    }

    pub fn para_texto(&self) -> String {
        let b = |v: bool| if v { "1" } else { "0" };
        format!(
            "iniciar_com_windows={}\nfechar_para_bandeja={}\nminimizar_para_bandeja={}\nmotor_ligado={}\nintervalo_motor_s={}\navisar_no_motor={}\nid_proprio={}\n",
            b(self.iniciar_com_windows),
            b(self.fechar_para_bandeja),
            b(self.minimizar_para_bandeja),
            b(self.motor_ligado),
            self.intervalo_motor_s,
            b(self.avisar_no_motor),
            b(self.id_proprio),
        )
    }

    /// Retorna os ajustes e se o arquivo ja existia (false = primeira execucao).
    pub fn carregar(caminho: &Path) -> (Self, bool) {
        match std::fs::read_to_string(caminho) {
            Ok(t) => (Self::de_texto(&t), true),
            Err(_) => (Self::default(), false),
        }
    }

    pub fn salvar(&self, caminho: &Path) -> std::io::Result<()> {
        std::fs::write(caminho, self.para_texto())
    }
}

/// Pasta do .exe (portatil). Se nao der para descobrir, usa a pasta atual.
pub fn pasta_do_exe() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta() {
        let a = Ajustes {
            iniciar_com_windows: false,
            intervalo_motor_s: 30,
            id_proprio: false,
            ..Ajustes::default()
        };
        assert_eq!(Ajustes::de_texto(&a.para_texto()), a);
    }

    #[test]
    fn texto_invalido_fica_no_padrao() {
        let a = Ajustes::de_texto("lixo\nintervalo_motor_s=abc\nmotor_ligado=talvez\n");
        assert_eq!(a, Ajustes::default());
    }

    #[test]
    fn intervalo_fica_nos_limites() {
        assert_eq!(
            Ajustes::de_texto("intervalo_motor_s=1").intervalo_motor_s,
            INTERVALO_MIN_S
        );
        assert_eq!(
            Ajustes::de_texto("intervalo_motor_s=999999").intervalo_motor_s,
            INTERVALO_MAX_S
        );
    }
}
