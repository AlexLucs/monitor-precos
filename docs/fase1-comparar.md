# Fase 1: comparar o `--checar` com o script Python

O `monitor-precos --checar` só lê arquivos; nada é gravado.

1. Rode o Python como de costume para gerar `_config.json` e `_estado.json`.
2. Na rede, lado a lado:
   - `python mateusmais_to_rss_v8.py --diagnostico`
   - `monitor-precos --checar --config _config.json --estado _estado.json --local local.json`
   (`local.json`: `{"latitude": .., "longitude": .., "codigo_ibge": ".."}`; não versionar.)
3. Mesmas respostas, sem rede: grave com `--diagnostico --salvar respostas.json` e rode
   `monitor-precos --checar --config _config.json --estado _estado.json --arquivo respostas.json`.
   Os preços, o menor preço e o motivo de cada produto devem coincidir.

Diferenças conhecidas: no modo `--arquivo` não existe "sem resposta" (o arquivo tem ou não
tem o produto). Volta de estoque após "sumido" aparece como aviso de preço novo.
