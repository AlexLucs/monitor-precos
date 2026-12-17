// Icone do app (circulo azul do Mateus com etiqueta de preco branca), desenhado em codigo.
// Usado pela janela, pela bandeja e pelo build.rs (que grava o .ico dentro do .exe), por
// isso sem dependencias e sem comentarios de modulo.

/// RGBA n x n do icone.
pub fn desenhar(n: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity((n * n * 4) as usize);
    let k = 32.0 / n as f32;
    for y in 0..n {
        for x in 0..n {
            // amostragem 4x4 para bordas suaves
            let (mut a, mut b) = (0u32, 0u32);
            for sy in 0..4 {
                for sx in 0..4 {
                    let fx = (x as f32 + (sx as f32 + 0.5) / 4.0) * k - 16.0;
                    let fy = (y as f32 + (sy as f32 + 0.5) / 4.0) * k - 16.0;
                    if fx * fx + fy * fy > 15.5 * 15.5 {
                        continue;
                    }
                    a += 1;
                    let (u, w) = ((fx + fy) * 0.707, (fy - fx) * 0.707);
                    // etiqueta deitada a 45 graus, ponta para cima e a esquerda, com furo
                    let corpo = (-3.5..10.5).contains(&u) && w.abs() < 6.0;
                    let ponta = (-10.0..-3.5).contains(&u) && w.abs() < (u + 10.0) * 0.92;
                    let furo = (u + 4.0).powi(2) + w * w < 3.2;
                    if (corpo || ponta) && !furo {
                        b += 1;
                    }
                }
            }
            let mistura = |azul: u32, branco: u32| -> u8 {
                (azul * (a - b) + branco * b).checked_div(a).unwrap_or(0) as u8
            };
            v.extend_from_slice(&[
                mistura(0x14, 255),
                mistura(0x47, 255),
                mistura(0xE6, 255),
                (a * 255 / 16) as u8,
            ]);
        }
    }
    v
}

/// Arquivo .ico (BMP 32 bits) com os tamanhos dados.
pub fn ico(tamanhos: &[u32]) -> Vec<u8> {
    let imagens: Vec<Vec<u8>> = tamanhos
        .iter()
        .map(|&n| {
            let rgba = desenhar(n);
            let mut d = Vec::new();
            let le32 = |d: &mut Vec<u8>, x: u32| d.extend_from_slice(&x.to_le_bytes());
            le32(&mut d, 40);
            le32(&mut d, n);
            le32(&mut d, n * 2);
            d.extend_from_slice(&1u16.to_le_bytes());
            d.extend_from_slice(&32u16.to_le_bytes());
            for _ in 0..6 {
                le32(&mut d, 0);
            }
            for y in (0..n).rev() {
                for x in 0..n {
                    let i = ((y * n + x) * 4) as usize;
                    d.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
                }
            }
            let linha = n.div_ceil(32) * 4;
            d.extend(std::iter::repeat_n(0u8, (linha * n) as usize));
            d
        })
        .collect();
    let mut f = Vec::new();
    f.extend_from_slice(&[0, 0, 1, 0]);
    f.extend_from_slice(&(tamanhos.len() as u16).to_le_bytes());
    let mut pos = 6 + 16 * tamanhos.len() as u32;
    for (&n, img) in tamanhos.iter().zip(&imagens) {
        let lado = if n >= 256 { 0 } else { n as u8 };
        f.extend_from_slice(&[lado, lado, 0, 0]);
        f.extend_from_slice(&1u16.to_le_bytes());
        f.extend_from_slice(&32u16.to_le_bytes());
        f.extend_from_slice(&(img.len() as u32).to_le_bytes());
        f.extend_from_slice(&pos.to_le_bytes());
        pos += img.len() as u32;
    }
    for img in imagens {
        f.extend_from_slice(&img);
    }
    f
}
