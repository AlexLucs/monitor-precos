//! Servidor HTTP minimo para testes (so com cfg(test) ou a feature de teste).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

/// O que o servidor devolve para um pedido.
pub struct Resposta {
    pub status: u16,
    pub corpo: Vec<u8>,
    pub atraso: Duration,
    /// Fecha a conexao depois de responder, sem avisar (simula servidor que derruba a ociosa).
    pub fechar: bool,
}

impl Resposta {
    pub fn json(v: Value) -> Self {
        Resposta {
            status: 200,
            corpo: v.to_string().into_bytes(),
            atraso: Duration::ZERO,
            fechar: false,
        }
    }
}

type Responder = dyn Fn(&str, &Value) -> Resposta + Send + Sync;

fn atender(stream: TcpStream, responder: Arc<Responder>) {
    let Ok(leitura) = stream.try_clone() else {
        return;
    };
    let mut leitor = BufReader::new(leitura);
    let mut escrita = stream;
    loop {
        let mut linha = String::new();
        if leitor.read_line(&mut linha).unwrap_or(0) == 0 {
            return;
        }
        let caminho = linha.split_whitespace().nth(1).unwrap_or("/").to_string();
        let mut tamanho = 0usize;
        loop {
            let mut h = String::new();
            if leitor.read_line(&mut h).unwrap_or(0) == 0 {
                return;
            }
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':')
                && k.eq_ignore_ascii_case("content-length")
            {
                tamanho = v.trim().parse().unwrap_or(0);
            }
        }
        let mut corpo = vec![0u8; tamanho];
        if leitor.read_exact(&mut corpo).is_err() {
            return;
        }
        let pedido: Value = serde_json::from_slice(&corpo).unwrap_or(Value::Null);
        let r = responder(&caminho, &pedido);
        std::thread::sleep(r.atraso);
        let cab = format!(
            "HTTP/1.1 {} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            r.status,
            r.corpo.len()
        );
        if escrita.write_all(cab.as_bytes()).is_err() || escrita.write_all(&r.corpo).is_err() {
            return;
        }
        let _ = escrita.flush();
        if r.fechar {
            let _ = escrita.shutdown(std::net::Shutdown::Both);
            return;
        }
    }
}

/// Sobe o servidor em 127.0.0.1 numa porta livre; devolve a URL base.
pub fn servidor_local(
    responder: impl Fn(&str, &Value) -> Resposta + Send + Sync + 'static,
) -> String {
    let ouvinte = TcpListener::bind("127.0.0.1:0").expect("porta de teste");
    let base = format!("http://{}", ouvinte.local_addr().expect("endereco"));
    let responder: Arc<Responder> = Arc::new(responder);
    std::thread::spawn(move || {
        for s in ouvinte.incoming().flatten() {
            let r = responder.clone();
            std::thread::spawn(move || atender(s, r));
        }
    });
    base
}
