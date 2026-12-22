//! Pedidos HTTP com prazo absoluto, limites de tamanho e reuso de conexao.

use std::time::{Duration, Instant};

use serde_json::Value;

use crate::constantes::{MAX_DESCOMPRIMIDO, TIMEOUT_CONEXAO, TIMEOUT_OCIOSO};
use crate::resposta::limpar_json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metodo {
    Get,
    Post,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resposta {
    pub ok: bool,
    pub http: Option<u16>,
    pub json: Option<Value>,
    pub erro: String,
    pub tempo: Duration,
    pub baixado: u64,
}

pub struct Cliente {
    base: String,
    agente: ureq::Agent,
}

fn erro(texto: impl Into<String>, inicio: Instant) -> Resposta {
    Resposta {
        ok: false,
        http: None,
        json: None,
        erro: texto.into(),
        tempo: inicio.elapsed(),
        baixado: 0,
    }
}

impl Cliente {
    pub fn novo(base: &str) -> Cliente {
        Cliente::com(base, false)
    }

    /// So aceita https, inclusive nos redirecionamentos (downloads da atualizacao).
    pub fn so_https() -> Cliente {
        Cliente::com("", true)
    }

    fn com(base: &str, so_https: bool) -> Cliente {
        let config = ureq::Agent::config_builder()
            .https_only(so_https)
            .http_status_as_error(false)
            .timeout_connect(Some(TIMEOUT_CONEXAO))
            .timeout_per_read(Some(TIMEOUT_OCIOSO))
            .user_agent("mateusmais")
            .build();
        Cliente {
            base: base.trim_end_matches('/').to_string(),
            agente: config.into(),
        }
    }

    /// GET de um arquivo (ex.: foto) pela URL completa, ate `limite` bytes.
    pub fn baixar(&self, url: &str, limite: u64, prazo: Duration) -> Result<Vec<u8>, String> {
        let mut r = self
            .agente
            .get(url)
            .config()
            .timeout_global(Some(prazo))
            .build()
            .call()
            .map_err(|e| format!("conexão: {e}"))?;
        if r.status() != 200 {
            return Err(format!("HTTP {}", r.status().as_u16()));
        }
        r.body_mut()
            .with_config()
            .limit(limite)
            .read_to_vec()
            .map_err(|e| format!("leitura: {e}"))
    }

    /// GET/POST ate o prazo absoluto. Nunca entra em panico: todo problema vira `erro`.
    /// Uma conexao reaproveitada que o servidor fechou e trocada por outra, uma vez
    /// (as consultas so leem: repetir e seguro).
    pub fn requisitar(
        &self,
        metodo: Metodo,
        caminho: &str,
        corpo: Option<&Value>,
        prazo: Instant,
    ) -> Resposta {
        let inicio = Instant::now();
        let r = self.uma_vez(metodo, caminho, corpo, prazo, inicio);
        if r.http.is_none() && r.erro.starts_with("conexão") && Instant::now() < prazo {
            return self.uma_vez(metodo, caminho, corpo, prazo, inicio);
        }
        r
    }

    fn uma_vez(
        &self,
        metodo: Metodo,
        caminho: &str,
        corpo: Option<&Value>,
        prazo: Instant,
        inicio: Instant,
    ) -> Resposta {
        let restante = prazo.saturating_duration_since(Instant::now());
        if restante.is_zero() {
            return erro("prazo de rede esgotado", inicio);
        }
        let url = format!("{}{}", self.base, caminho);
        let resultado = match metodo {
            Metodo::Get => {
                let mut req = self
                    .agente
                    .get(&url)
                    .config()
                    .timeout_global(Some(restante))
                    .build();
                for (k, v) in CABECALHOS_PEDIDO {
                    req = req.header(k, v);
                }
                req.call()
            }
            Metodo::Post => {
                let dados = corpo.map(Value::to_string).unwrap_or_default();
                let mut req = self
                    .agente
                    .post(&url)
                    .config()
                    .timeout_global(Some(restante))
                    .build();
                for (k, v) in CABECALHOS_PEDIDO {
                    req = req.header(k, v);
                }
                req.header("Content-Type", "application/json")
                    .send(dados.as_bytes())
            }
        };
        let mut resp = match resultado {
            Ok(r) => r,
            Err(e) => return erro(descrever(&e), inicio),
        };
        let status = resp.status().as_u16();
        let bytes = match resp
            .body_mut()
            .with_config()
            .limit(MAX_DESCOMPRIMIDO)
            .read_to_vec()
        {
            Ok(b) => b,
            Err(ureq::Error::BodyExceedsLimit(_)) => {
                let mut r = erro(
                    format!("resposta maior que {MAX_DESCOMPRIMIDO} bytes"),
                    inicio,
                );
                r.http = Some(status);
                return r;
            }
            Err(e) => {
                let mut r = erro(descrever(&e), inicio);
                r.http = Some(status);
                return r;
            }
        };
        let baixado = bytes.len() as u64;
        let texto = String::from_utf8_lossy(&bytes);
        let texto = texto.strip_prefix('\u{feff}').unwrap_or(&texto);
        match serde_json::from_str::<Value>(texto) {
            Ok(j) => {
                let ok = (200..300).contains(&status);
                Resposta {
                    ok,
                    http: Some(status),
                    json: Some(limpar_json(j)),
                    erro: if ok {
                        String::new()
                    } else {
                        format!("HTTP {status}")
                    },
                    tempo: inicio.elapsed(),
                    baixado,
                }
            }
            Err(e) => Resposta {
                ok: false,
                http: Some(status),
                json: None,
                erro: format!("resposta não é JSON ({e})"),
                tempo: inicio.elapsed(),
                baixado,
            },
        }
    }
}

/// Cabecalhos do Python, menos Accept-Encoding (o ureq pede gzip e descomprime sozinho)
/// e User-Agent (configurado no agente).
const CABECALHOS_PEDIDO: [(&str, &str); 1] = [("Accept", "application/json")];

fn descrever(e: &ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(_) => "prazo de rede esgotado".to_string(),
        ureq::Error::Io(io) => format!("conexão: {io}"),
        ureq::Error::ConnectionFailed => "conexão: falhou".to_string(),
        ureq::Error::HostNotFound => "endereço não encontrado".to_string(),
        outro => format!("rede: {outro}"),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::servidor_teste::{Resposta as R, servidor_local};
    use serde_json::json;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn prazo(s: u64) -> Instant {
        Instant::now() + Duration::from_secs(s)
    }

    #[test]
    fn baixa_bytes_com_limite() {
        let base = servidor_local(|caminho, _| R {
            status: if caminho == "/f.jpg" { 200 } else { 404 },
            corpo: b"0123456789".to_vec(),
            atraso: Duration::ZERO,
            fechar: false,
        });
        let c = Cliente::novo(&base);
        let prazo = Duration::from_secs(5);
        assert_eq!(
            c.baixar(&format!("{base}/f.jpg"), 100, prazo).unwrap(),
            b"0123456789"
        );
        assert!(c.baixar(&format!("{base}/f.jpg"), 4, prazo).is_err());
        assert!(
            c.baixar(&format!("{base}/x"), 100, prazo)
                .unwrap_err()
                .contains("404")
        );
    }

    #[test]
    fn post_com_json_responde_ok() {
        let base = servidor_local(|c, p| R::json(json!({"caminho": c, "eco": p})));
        let r = Cliente::novo(&base).requisitar(
            Metodo::Post,
            "/x?a=1",
            Some(&json!({"k": 1})),
            prazo(5),
        );
        assert!(r.ok, "{}", r.erro);
        assert_eq!(r.http, Some(200));
        assert_eq!(r.json, Some(json!({"caminho": "/x?a=1", "eco": {"k": 1}})));
    }

    #[test]
    fn conexao_fechada_pelo_servidor_e_trocada() {
        let n = Arc::new(AtomicUsize::new(0));
        let n2 = n.clone();
        let base = servidor_local(move |_, _| {
            n2.fetch_add(1, Ordering::SeqCst);
            R {
                fechar: true,
                ..R::json(json!({"hits": []}))
            }
        });
        let c = Cliente::novo(&base);
        for _ in 0..3 {
            let r = c.requisitar(Metodo::Post, "/x", Some(&json!({})), prazo(5));
            assert!(r.ok, "{}", r.erro);
        }
        assert_eq!(n.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn prazo_vale_na_leitura() {
        let base = servidor_local(|_, _| R {
            atraso: Duration::from_secs(3),
            ..R::json(json!({}))
        });
        let t0 = Instant::now();
        let r = Cliente::novo(&base).requisitar(
            Metodo::Get,
            "/x",
            None,
            Instant::now() + Duration::from_secs(1),
        );
        assert!(!r.ok);
        assert!(
            t0.elapsed() < Duration::from_millis(2500),
            "{:?}",
            t0.elapsed()
        );
    }

    #[test]
    fn prazo_esgotado_nem_tenta() {
        let base = servidor_local(|_, _| R::json(json!({})));
        let r = Cliente::novo(&base).requisitar(Metodo::Get, "/x", None, Instant::now());
        assert_eq!(r.erro, "prazo de rede esgotado");
        assert_eq!(r.http, None);
    }

    #[test]
    fn resposta_grande_demais_e_erro() {
        let grande = vec![b' '; (crate::constantes::MAX_DESCOMPRIMIDO + 10) as usize];
        let base = servidor_local(move |_, _| R {
            status: 200,
            corpo: grande.clone(),
            atraso: Duration::ZERO,
            fechar: false,
        });
        let r = Cliente::novo(&base).requisitar(Metodo::Get, "/x", None, prazo(20));
        assert!(!r.ok);
        assert!(r.erro.contains("maior"), "{}", r.erro);
    }

    #[test]
    fn nao_json_e_erro() {
        let base = servidor_local(|_, _| R {
            status: 200,
            corpo: b"<html>".to_vec(),
            atraso: Duration::ZERO,
            fechar: false,
        });
        let r = Cliente::novo(&base).requisitar(Metodo::Get, "/x", None, prazo(5));
        assert!(!r.ok && r.erro.contains("não é JSON"), "{}", r.erro);
    }

    #[test]
    fn http_500_com_json_nao_e_ok() {
        let base = servidor_local(|_, _| R {
            status: 500,
            ..R::json(json!({"message": "x"}))
        });
        let r = Cliente::novo(&base).requisitar(Metodo::Get, "/x", None, prazo(5));
        assert!(!r.ok);
        assert_eq!(r.http, Some(500));
        assert_eq!(r.erro, "HTTP 500");
    }

    #[test]
    fn sem_servidor_e_falha_de_rede() {
        let r = Cliente::novo("http://127.0.0.1:1").requisitar(Metodo::Get, "/x", None, prazo(5));
        assert!(!r.ok && r.http.is_none() && !r.erro.is_empty());
    }
}
