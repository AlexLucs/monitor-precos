//! Icone desenhado no codigo (sem arquivo de imagem): quadrado verde arredondado
//! com tres barras brancas. Tambem grava um PNG simples para o aviso do Windows.

use std::path::PathBuf;

/// Pixels RGBA de um icone quadrado de `lado` x `lado`.
pub fn rgba(lado: u32) -> (Vec<u8>, u32) {
    let n = lado as f32;
    let raio = n * 0.22;
    let mut px = vec![0u8; (lado * lado * 4) as usize];
    // barras: (inicio x, fim x, altura relativa)
    let barras = [(0.20, 0.36, 0.35), (0.42, 0.58, 0.55), (0.64, 0.80, 0.75)];
    for y in 0..lado {
        for x in 0..lado {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // distancia ao canto arredondado
            let cx = fx.clamp(raio, n - raio);
            let cy = fy.clamp(raio, n - raio);
            let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            let alfa = (raio - d + 0.5).clamp(0.0, 1.0);
            if alfa <= 0.0 {
                continue;
            }
            let (rx, ry) = (fx / n, fy / n);
            let barra = barras
                .iter()
                .any(|&(x0, x1, h)| rx >= x0 && rx < x1 && ry >= 0.85 - h && ry < 0.85);
            let cor: [u8; 3] = if barra {
                [255, 255, 255]
            } else {
                [0x1e, 0x8e, 0x3e]
            };
            let i = ((y * lado + x) * 4) as usize;
            px[i..i + 3].copy_from_slice(&cor);
            px[i + 3] = (alfa * 255.0) as u8;
        }
    }
    (px, lado)
}

pub fn caminho_png() -> PathBuf {
    crate::ajustes::pasta_do_exe().join("fase0_icone.png")
}

/// Grava o icone em PNG (sem compressao) ao lado do .exe.
pub fn gravar_png() -> std::io::Result<()> {
    let (px, lado) = rgba(64);
    std::fs::write(caminho_png(), png(&px, lado, lado))
}

fn crc32(dados: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in dados {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(dados: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in dados {
        a = (a + x as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn bloco(saida: &mut Vec<u8>, tipo: &[u8; 4], dados: &[u8]) {
    saida.extend_from_slice(&(dados.len() as u32).to_be_bytes());
    let inicio = saida.len();
    saida.extend_from_slice(tipo);
    saida.extend_from_slice(dados);
    let crc = crc32(&saida[inicio..]);
    saida.extend_from_slice(&crc.to_be_bytes());
}

/// PNG RGBA 8 bits com deflate "stored" (sem compressao).
pub fn png(rgba: &[u8], largura: u32, altura: u32) -> Vec<u8> {
    let mut bruto = Vec::with_capacity(rgba.len() + altura as usize);
    for linha in rgba.chunks(largura as usize * 4) {
        bruto.push(0); // filtro "nenhum"
        bruto.extend_from_slice(linha);
    }
    let mut z = vec![0x78, 0x01];
    let partes: Vec<&[u8]> = bruto.chunks(65_535).collect();
    for (i, parte) in partes.iter().enumerate() {
        z.push(u8::from(i + 1 == partes.len()));
        let len = parte.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(parte);
    }
    z.extend_from_slice(&adler32(&bruto).to_be_bytes());

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&largura.to_be_bytes());
    ihdr.extend_from_slice(&altura.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);

    let mut saida = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bloco(&mut saida, b"IHDR", &ihdr);
    bloco(&mut saida, b"IDAT", &z);
    bloco(&mut saida, b"IEND", &[]);
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn crc_e_adler_conhecidos() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
    }

    #[test]
    fn icone_tem_tamanho_certo_e_canto_transparente() {
        let (px, lado) = rgba(32);
        assert_eq!(px.len(), 32 * 32 * 4);
        assert_eq!(lado, 32);
        assert_eq!(px[3], 0); // canto (0,0) transparente
        let meio = ((16 * 32 + 16) * 4 + 3) as usize;
        assert_eq!(px[meio], 255);
    }

    #[test]
    fn png_comeca_com_assinatura() {
        let (px, lado) = rgba(16);
        let p = png(&px, lado, lado);
        assert_eq!(&p[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        assert_eq!(&p[12..16], b"IHDR");
    }
}
