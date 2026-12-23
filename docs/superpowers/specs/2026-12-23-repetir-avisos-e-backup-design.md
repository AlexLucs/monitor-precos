# Repetir avisos não confirmados e backup diário (0.5.6)

Plano aprovado pelo Leon em 23/12/2026.

## Repetição dos avisos

- O aviso aparece na hora e pode se repetir até 3 vezes, a cada 1 hora (Ajustes: ligar, tempo, vezes).
- Confirma: clicar na notificação, o botão "Entendi" dela ou marcar como lido. Fechar no X não confirma.
- Confirmar pela notificação só encerra a repetição; o aviso segue não lido na aba Avisos.
- Quando a hora de um aviso vence, a notificação leva todos os que faltam confirmar, e a contagem de tempo recomeça para todos.
- Só repete com teclado ou mouse usado nos últimos 5 minutos; senão espera, sem gastar a vez.
- Novidade do mesmo produto substitui a anterior, com contagem nova. Pausa, avisos desligados e o tempo mínimo entre avisos valem também para as repetições.
- Estado no banco (migração 4): `confirmado`, `repeticoes`, `mostrado_em`. Avisos anteriores à 0.5.6 não se repetem.

Descartado: notificação fixa na tela até o clique (atrapalha) e repetição sem limite (cansa).

## Backup diário

- `copias/copia-diaria-AAAA-MM-DD.db`, feito a partir das 3h com o app aberto há 10 minutos, na thread da agenda, entre checagens.
- Escrito com nome provisório e renomeado quando completo; só então saem as diárias além das 3 mais novas.
- Falha: nova tentativa em 1 hora. As cópias de migração e de apagar histórico não entram no limite.
