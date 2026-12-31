//! Exportar o grafico da tela (Historico ou Comparar) para um .html que abre offline,
//! no estilo das paginas do script antigo (degraus, tracejado depois de 24 h sem
//! checagem), e um .csv com os mesmos pontos.

use std::io::Write;
use std::path::{Path, PathBuf};

use nucleo::valores::{data_hora, reais};

use crate::tela::modelo::falta;

/// Uma linha do grafico. `pontos`: (quando "AAAA-MM-DDTHH:MM...", centavos; None = sem
/// preco, sem o produto em nenhuma loja).
#[derive(Debug, Clone)]
pub struct Serie {
    pub nome: String,
    pub barcode: String,
    pub pontos: Vec<(String, Option<i64>, bool)>,
}

/// As mesmas cores das linhas da tela no tema claro.
const CORES: [&str; 8] = [
    "#1447e6", "#c2410c", "#009688", "#d92d6b", "#8e44ad", "#5d8c00", "#b47a09", "#64748b",
];
const W: f64 = 860.0;
const H: f64 = 320.0;
const ML: f64 = 64.0;
const MR: f64 = 16.0;
const MT: f64 = 14.0;
const MB: f64 = 30.0;

fn minutos(q: &str) -> Option<i64> {
    let t = chrono::NaiveDateTime::parse_from_str(q.get(..16)?, "%Y-%m-%dT%H:%M").ok()?;
    Some(t.and_utc().timestamp() / 60)
}

fn esc(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// CSV para planilha brasileira: separador ";" e preco com virgula.
pub fn csv(series: &[Serie], unidade: &str) -> String {
    let mut t = format!("produto;codigo;data_hora;menor_preco ({unidade})\n");
    for s in series {
        let mut nome = s.nome.replace(['"', ';', '\n', '\r'], " ");
        // nome que comeca com = + - @ viraria formula no Excel
        if nome.starts_with(['=', '+', '-', '@']) {
            nome.insert(0, '\'');
        }
        for (q, v, sem_produto) in &s.pontos {
            let preco = v.map_or_else(|| falta(*sem_produto).into(), reais);
            // ="...": o Excel mostra o codigo inteiro, e nao 7,89E+12
            t.push_str(&format!(
                "{nome};=\"{}\";{};{preco}\n",
                s.barcode,
                data_hora(q)
            ));
        }
    }
    t
}

/// Valores "redondos" para a grade do eixo y.
fn marcas_y(lo: i64, hi: i64) -> Vec<i64> {
    let faixa = (hi - lo).max(1);
    let passo = [
        1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 5000, 10_000,
    ]
    .into_iter()
    .find(|p| faixa / p <= 5)
    .unwrap_or(20_000);
    let mut v = (lo / passo) * passo;
    let mut r = Vec::new();
    while v <= hi + passo {
        r.push(v);
        v += passo;
    }
    r
}

/// O svg do grafico em degraus. `agora` em minutos (a ultima linha vai ate ele).
pub fn svg(series: &[Serie], alvo: Option<i64>, agora: i64) -> String {
    let pts: Vec<Vec<(i64, Option<i64>, &str)>> = series
        .iter()
        .map(|s| {
            s.pontos
                .iter()
                .filter_map(|(q, v, _)| Some((minutos(q)?, *v, q.as_str())))
                .collect()
        })
        .collect();
    let vals: Vec<i64> = pts
        .iter()
        .flatten()
        .filter_map(|p| p.1)
        .chain(alvo)
        .collect();
    let (Some(&vmin), Some(&vmax)) = (vals.iter().min(), vals.iter().max()) else {
        return "<p class=\"vazio\">Sem preços no período.</p>".into();
    };
    let t0 = pts.iter().flatten().map(|p| p.0).min().unwrap_or(agora);
    let t1 = agora.max(pts.iter().flatten().map(|p| p.0).max().unwrap_or(agora));
    let span = (t1 - t0).max(1) as f64;
    let grade = marcas_y(vmin, vmax);
    let lo = *grade.first().unwrap_or(&vmin);
    let hi = (*grade.last().unwrap_or(&vmax)).max(lo + 1);
    let (pw, ph) = (W - ML - MR, H - MT - MB);
    let px = |t: i64| ML + (t - t0) as f64 / span * pw;
    let py = |v: i64| MT + (hi - v) as f64 / (hi - lo) as f64 * ph;
    let mut s = format!(
        "<svg viewBox=\"0 0 {W} {H}\" role=\"img\" aria-label=\"Menor preço a cada checagem\">"
    );
    for v in &grade {
        let y = py(*v);
        s += &format!(
            "<line class=\"grade\" x1=\"{ML}\" x2=\"{}\" y1=\"{y:.1}\" y2=\"{y:.1}\"/>\
             <text class=\"eixo\" x=\"{}\" y=\"{:.1}\" text-anchor=\"end\">{}</text>",
            W - MR,
            ML - 6.0,
            y + 4.0,
            reais(*v)
        );
    }
    let n_x = 6;
    for i in 0..=n_x {
        let t = t0 + (t1 - t0) * i / n_x;
        let x = px(t);
        let rot = chrono::DateTime::from_timestamp(t * 60, 0)
            .map(|d| d.format("%d/%m").to_string())
            .unwrap_or_default();
        s += &format!(
            "<line class=\"marca\" x1=\"{x:.1}\" x2=\"{x:.1}\" y1=\"{}\" y2=\"{}\"/>\
             <text class=\"eixo\" x=\"{x:.1}\" y=\"{}\" text-anchor=\"middle\">{rot}</text>",
            H - MB,
            H - MB + 4.0,
            H - 10.0
        );
    }
    if let Some(a) = alvo {
        let y = py(a);
        s += &format!(
            "<line class=\"alvo\" x1=\"{ML}\" x2=\"{}\" y1=\"{y:.1}\" y2=\"{y:.1}\"/>\
             <text class=\"eixo alvo-txt\" x=\"{}\" y=\"{:.1}\" text-anchor=\"end\">alvo {}</text>",
            W - MR,
            W - MR,
            y - 4.0,
            reais(a)
        );
    }
    for (i, (serie, p)) in series.iter().zip(&pts).enumerate() {
        let cor = CORES[i % CORES.len()];
        let (mut cheio, mut trac) = (String::new(), String::new());
        for k in 0..p.len() {
            let (ta, Some(va), _) = p[k] else { continue };
            let (tb, vb) = p.get(k + 1).map(|b| (b.0, b.1)).unwrap_or((t1, None));
            let alvo_t = if k + 1 < p.len() { tb } else { t1 };
            if alvo_t <= ta {
                continue;
            }
            let d = format!("M{:.1} {:.1}H{:.1}", px(ta), py(va), px(alvo_t));
            if alvo_t - ta > 24 * 60 {
                trac += &d;
            } else {
                cheio += &d;
            }
            if k + 1 < p.len()
                && let Some(vb) = vb
                && vb != va
            {
                cheio += &format!("M{:.1} {:.1}V{:.1}", px(tb), py(va), py(vb));
            }
        }
        for (d, cl) in [(cheio, "linha"), (trac, "linha lacuna")] {
            if !d.is_empty() {
                s += &format!("<path class=\"{cl}\" style=\"stroke:{cor}\" d=\"{d}\"/>");
            }
        }
        for (t, v, q) in p {
            if let Some(v) = v {
                s += &format!(
                    "<circle class=\"ponto\" style=\"fill:{cor}\" cx=\"{:.1}\" cy=\"{:.1}\" r=\"3\">\
                     <title>{} · R$ {} · {}</title></circle>",
                    px(*t),
                    py(*v),
                    esc(&serie.nome),
                    reais(*v),
                    data_hora(q)
                );
            }
        }
    }
    s + "</svg>"
}

const CSS: &str = ":root{--fundo:#f7f7f5;--cartao:#fff;--texto:#1d1d1b;--suave:#6b6b66;--borda:#e2e1dc;--grade:#efeee9;--alvo:#2f7d4f;color-scheme:light}
@media (prefers-color-scheme: dark){:root{--fundo:#151514;--cartao:#1f1f1d;--texto:#ecebe6;--suave:#a3a29b;--borda:#34332f;--grade:#262523;--alvo:#5cc98a;color-scheme:dark}}
*{box-sizing:border-box}
body{margin:0;background:var(--fundo);color:var(--texto);font:15px/1.45 system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif}
main{max-width:900px;margin:0 auto;padding:16px 16px 48px}
h1{font-size:22px;margin:0 0 2px}
.sub{color:var(--suave);font-size:13px;margin:0 0 14px}
section{background:var(--cartao);border:1px solid var(--borda);border-radius:10px;padding:16px;margin-bottom:18px}
svg{width:100%;height:auto;display:block}
.grade{stroke:var(--grade);stroke-width:1}
.marca{stroke:var(--suave);stroke-width:1}
.eixo{fill:var(--suave);font-size:11px;font-variant-numeric:tabular-nums}
.linha{fill:none;stroke-width:2;stroke-linecap:round}
.linha.lacuna{stroke-dasharray:4 4;opacity:.7}
.ponto{cursor:default}
.alvo{stroke:var(--alvo);stroke-width:1.5;stroke-dasharray:5 4}
.alvo-txt{fill:var(--alvo)}
table{border-collapse:collapse;width:100%;font-size:14px;font-variant-numeric:tabular-nums}
td,th{padding:6px 8px;border-bottom:1px solid var(--borda);text-align:left}
th{color:var(--suave);font-weight:600;font-size:12px}
.cor{display:inline-block;width:10px;height:10px;border-radius:50%;margin-right:6px}
.vazio{color:var(--suave)}";

/// Pagina completa. `agora`: "AAAA-MM-DDTHH:MM" da exportacao.
pub fn html(
    titulo: &str,
    unidade: &str,
    series: &[Serie],
    alvo: Option<i64>,
    agora: &str,
) -> String {
    let fim = minutos(agora).unwrap_or(0);
    let mut linhas = String::new();
    for (i, s) in series.iter().enumerate() {
        let v: Vec<i64> = s.pontos.iter().filter_map(|p| p.1).collect();
        let f = |x: Option<&i64>| x.map(|c| format!("R$ {}", reais(*c))).unwrap_or("—".into());
        let ultimo = s.pontos.last().map(|p| match p.1 {
            Some(c) => format!("R$ {}", reais(c)),
            None => falta(p.2).into(),
        });
        linhas += &format!(
            "<tr><td><span class=\"cor\" style=\"background:{}\"></span>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            CORES[i % CORES.len()],
            esc(&s.nome),
            f(v.iter().min()),
            f(v.iter().max()),
            ultimo.unwrap_or("—".into()),
            s.pontos.len()
        );
    }
    format!(
        "<!doctype html><html lang=\"pt-BR\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{t}</title><style>{CSS}</style></head><body><main>\
         <h1>{t}</h1><p class=\"sub\">Menor preço ({u}) a cada checagem · exportado em {quando} · \
         passe o mouse num ponto para ver o preço e a hora</p>\
         <section>{g}</section><section><table><tr><th>Produto</th><th>Menor</th><th>Maior</th>\
         <th>Último</th><th>Checagens</th></tr>{linhas}</table></section>\
         </main></body></html>",
        t = esc(titulo),
        u = esc(unidade),
        quando = data_hora(agora),
        g = svg(series, alvo, fim),
    )
}

/// Quanto do nome do produto entra no nome do arquivo.
const NOME_MAX: usize = 40;

/// Nome de arquivo sem caracteres proibidos no Windows.
pub fn nome_arquivo(base: &str) -> String {
    let limpo: String = base
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let limpo = limpo.split_whitespace().collect::<Vec<_>>().join(" ");
    let limpo: String = limpo.chars().take(NOME_MAX).collect();
    let limpo = limpo.trim_end().to_string();
    if limpo.is_empty() {
        "historico".into()
    } else {
        limpo
    }
}

/// Data e hora curtas que entram no nome dos dois arquivos: "2026-12-22 1530".
pub const FORMATO_CARIMBO: &str = "%Y-%m-%d %H%M";

/// Caminhos (.html, .csv) a partir do que a pessoa escolheu: mesmo nome nos dois, sempre
/// com o carimbo e sem repetir nenhum arquivo que ja exista.
fn par_livre(escolhido: &Path, carimbo: &str) -> (PathBuf, PathBuf) {
    let nome = escolhido
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    // so tira a extensao conhecida: "Coca 1.5L" nao perde o ".5L"
    let sem_ext = nome
        .rsplit_once('.')
        .filter(|(_, e)| ["html", "htm", "csv"].contains(&e.to_lowercase().as_str()))
        .map_or(nome.as_str(), |(n, _)| n)
        .trim();
    let base = if sem_ext.contains(carimbo) {
        sem_ext.to_string()
    } else {
        format!("{sem_ext} {carimbo}").trim().to_string()
    };
    let pasta = escolhido.parent().unwrap_or(Path::new(""));
    let mut n = 1;
    loop {
        let nome = if n == 1 {
            base.clone()
        } else {
            format!("{base} ({n})")
        };
        let par = (
            pasta.join(format!("{nome}.html")),
            pasta.join(format!("{nome}.csv")),
        );
        if !par.0.exists() && !par.1.exists() {
            return par;
        }
        n += 1;
    }
}

/// Grava um arquivo que ainda nao existe (nunca por cima de outro).
fn gravar_novo(arq: &Path, dados: &[u8]) -> Result<(), String> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(arq)
        .and_then(|mut a| a.write_all(dados))
        .map_err(|e| format!("{}: {e}", arq.display()))
}

/// Grava o .html e o .csv (mesmo nome, com o carimbo) e devolve os dois caminhos.
pub fn gravar(
    escolhido: &Path,
    carimbo: &str,
    html_txt: &str,
    csv_txt: &str,
) -> Result<(PathBuf, PathBuf), String> {
    let (html_arq, csv_arq) = par_livre(escolhido, carimbo);
    gravar_novo(&html_arq, html_txt.as_bytes())?;
    // BOM: o Excel reconhece o UTF-8 (acentos)
    let mut b = vec![0xEF, 0xBB, 0xBF];
    b.extend_from_slice(csv_txt.as_bytes());
    gravar_novo(&csv_arq, &b)?;
    Ok((html_arq, csv_arq))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn serie() -> Serie {
        Serie {
            nome: "Leite <Integral>".into(),
            barcode: "789".into(),
            pontos: vec![
                ("2026-12-01T08:00".into(), Some(599), false),
                ("2026-12-01T14:00".into(), Some(549), false),
                ("2026-12-03T14:00".into(), None, false),
                ("2026-12-03T20:00".into(), Some(579), false),
            ],
        }
    }

    #[test]
    fn csv_com_virgula_e_sem_estoque() {
        let t = csv(&[serie()], "un");
        let l: Vec<&str> = t.lines().collect();
        assert_eq!(l[0], "produto;codigo;data_hora;menor_preco (un)");
        assert_eq!(l[1], "Leite <Integral>;=\"789\";01/12/2026 08:00;5,99");
        assert_eq!(
            l[3],
            "Leite <Integral>;=\"789\";03/12/2026 14:00;sem estoque"
        );
        assert_eq!(l.len(), 5);
    }

    #[test]
    fn cores_iguais_as_da_tela() {
        for (hex, c) in CORES.iter().zip(crate::tela::historico::CORES) {
            assert_eq!(*hex, format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()));
        }
    }

    #[test]
    fn csv_nao_vira_formula() {
        let mut s = serie();
        s.nome = "=HYPERLINK(\"x\")".into();
        let t = csv(&[s], "un");
        assert!(
            t.lines()
                .nth(1)
                .is_some_and(|l| l.starts_with("'=HYPERLINK( x )"))
        );
    }

    #[test]
    fn html_tem_degraus_tracejado_e_dica_por_ponto() {
        let h = html("Histórico", "un", &[serie()], Some(500), "2026-12-04T08:00");
        assert!(h.contains("<svg"));
        assert!(h.contains("Leite &lt;Integral&gt;"), "nome escapado");
        assert!(!h.contains("<Integral>"));
        assert!(h.contains("linha lacuna"), "2 dias sem checagem: tracejado");
        assert!(h.contains("R$ 5,49 · 01/12/2026 14:00"));
        assert!(h.contains("alvo 5,00"));
        // degraus: so comandos H e V depois de cada M
        let d = h
            .split("d=\"")
            .skip(1)
            .map(|p| p.split('"').next().unwrap_or(""));
        for caminho in d {
            assert!(!caminho.contains('L'), "sem diagonais: {caminho}");
        }
    }

    #[test]
    fn sem_precos_nao_quebra() {
        let s = Serie {
            nome: "x".into(),
            barcode: "1".into(),
            pontos: vec![("2026-12-01T08:00".into(), None, false)],
        };
        assert!(svg(&[s], None, 0).contains("Sem preços"));
    }

    #[test]
    fn nome_de_arquivo_seguro() {
        assert_eq!(nome_arquivo("Café 3:1 / 500g?"), "Café 3 1 500g");
        assert_eq!(nome_arquivo("///"), "historico");
    }

    #[test]
    fn exporta_sem_repetir_nome() {
        let d = std::env::temp_dir().join(format!("mp-exp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let q = "2026-12-22 1530";
        let nome = |p: &Path| p.file_name().unwrap().to_string_lossy().to_string();
        // nome sugerido (ja com o carimbo)
        let (h, c) = gravar(&d.join("Coca Zero 2026-12-22 1530.html"), q, "h1", "c1").unwrap();
        assert_eq!(nome(&h), "Coca Zero 2026-12-22 1530.html");
        assert_eq!(nome(&c), "Coca Zero 2026-12-22 1530.csv");
        // de novo no mesmo minuto: os dois ganham o mesmo numero e nada e trocado
        let (h2, c2) = gravar(&h, q, "h2", "c2").unwrap();
        assert_eq!(nome(&h2), "Coca Zero 2026-12-22 1530 (2).html");
        assert_eq!(nome(&c2), "Coca Zero 2026-12-22 1530 (2).csv");
        assert_eq!(std::fs::read_to_string(&h).unwrap(), "h1");
        // nome digitado: recebe data e hora; um .csv que ja existia fica como estava
        std::fs::write(d.join("leite 1.5L 2026-12-22 1530.csv"), "meu").unwrap();
        let (h3, c3) = gravar(&d.join("leite 1.5L"), q, "h3", "c3").unwrap();
        assert_eq!(nome(&h3), "leite 1.5L 2026-12-22 1530 (2).html");
        assert_eq!(nome(&c3), "leite 1.5L 2026-12-22 1530 (2).csv");
        let meu = std::fs::read_to_string(d.join("leite 1.5L 2026-12-22 1530.csv"));
        assert_eq!(meu.unwrap(), "meu");
        let _ = std::fs::remove_dir_all(&d);
    }
}
