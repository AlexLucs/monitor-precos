//! Localizacao (latitude, longitude e codigo IBGE da cidade) a partir do CEP,
//! pela AwesomeAPI CEP (gratuita, sem chave): https://cep.awesomeapi.com.br/json/<cep>

use std::time::{Duration, Instant};

use serde_json::Value;

use crate::http::{Cliente, Metodo};
use crate::lojas::Local;

pub const API_CEP: &str = "https://cep.awesomeapi.com.br";
const PRAZO_CEP: Duration = Duration::from_secs(10);

/// "01001-000", "01001000" ou " 01.001-000 " viram "01001000"; o resto e erro.
pub fn normalizar_cep(s: &str) -> Result<String, String> {
    let d: String = s
        .chars()
        .filter(|c| !matches!(c, '-' | '.' | ' '))
        .collect();
    if d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()) {
        Ok(d)
    } else {
        Err(format!(
            "CEP inválido: \"{}\" (use 8 dígitos, ex.: 01001000)",
            s.trim()
        ))
    }
}

fn numero(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .filter(|f: &f64| f.is_finite())
}

/// Resposta da AwesomeAPI: {"lat": "-23.5", "lng": "-46.6", "city_ibge": "3550308", ...}
pub fn local_da_resposta(v: &Value) -> Option<Local> {
    let latitude = numero(v.get("lat")).filter(|f| (-90.0..=90.0).contains(f))?;
    let longitude = numero(v.get("lng")).filter(|f| (-180.0..=180.0).contains(f))?;
    let codigo_ibge = match v.get("city_ibge")? {
        Value::String(s) if !s.trim().is_empty() => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    Some(Local {
        latitude,
        longitude,
        codigo_ibge,
    })
}

pub fn local_por_cep(base: &str, cep: &str) -> Result<Local, String> {
    let cep = normalizar_cep(cep)?;
    let r = Cliente::novo(base).requisitar(
        Metodo::Get,
        &format!("/json/{cep}"),
        None,
        Instant::now() + PRAZO_CEP,
    );
    match (r.http, &r.json) {
        (Some(200), Some(v)) => {
            local_da_resposta(v).ok_or(format!("CEP {cep}: o serviço não informou a localização"))
        }
        (Some(404), _) => Err(format!("CEP {cep} não encontrado")),
        (Some(429), _) => {
            Err("serviço de CEP sem cota no momento (limite de consultas); tente mais tarde".into())
        }
        _ => Err(format!("serviço de CEP sem resposta: {}", r.erro)),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::servidor_teste::{Resposta, servidor_local};
    use serde_json::json;
    use std::time::Duration;

    fn resp(status: u16, v: Value) -> Resposta {
        Resposta {
            status,
            corpo: v.to_string().into_bytes(),
            atraso: Duration::ZERO,
            fechar: false,
        }
    }

    #[test]
    fn normaliza_cep() {
        assert_eq!(normalizar_cep(" 01.001-000 ").unwrap(), "01001000");
        assert!(normalizar_cep("0100100").is_err());
        assert!(normalizar_cep("0100100a").is_err());
        assert!(
            normalizar_cep("local.json")
                .unwrap_err()
                .contains("CEP inválido")
        );
    }

    #[test]
    fn le_a_resposta() {
        let l =
            local_da_resposta(&json!({"lat": "-23.5", "lng": "-46.65", "city_ibge": "3550308"}))
                .unwrap();
        assert_eq!(
            (l.latitude, l.longitude, l.codigo_ibge.as_str()),
            (-23.5, -46.65, "3550308")
        );
        assert!(local_da_resposta(&json!({"lat": "", "lng": "-44", "city_ibge": "1"})).is_none());
        assert!(local_da_resposta(&json!({"lat": "-2", "lng": "-44"})).is_none());
        assert!(
            local_da_resposta(&json!({"lat": "200", "lng": "-44", "city_ibge": "1"})).is_none()
        );
    }

    #[test]
    fn consulta_pelo_servidor() {
        let base = servidor_local(|caminho, _| match caminho {
            "/json/01001000" => resp(
                200,
                json!({"lat": "-23.5", "lng": "-46.6", "city_ibge": "3550308"}),
            ),
            "/json/11111111" => resp(429, json!({"code": "QuotaExceeded"})),
            _ => resp(404, json!({"code": "not_found"})),
        });
        assert_eq!(
            local_por_cep(&base, "01001-000").unwrap().codigo_ibge,
            "3550308"
        );
        assert!(
            local_por_cep(&base, "00000000")
                .unwrap_err()
                .contains("não encontrado")
        );
        assert!(
            local_por_cep(&base, "11111111")
                .unwrap_err()
                .contains("sem cota")
        );
    }
}
