# Fase 6: instalador e versões — desenho

**Data:** 17/12/2026 · **Situação:** aguardando aprovação do usuário.

## Por quê
Até aqui o app é um .exe solto que o usuário compila. Para usar no dia a dia (e passar para
outras pessoas) falta instalar com um clique, ter atalho no Iniciar, notificações com o
nome e o ícone do app (hoje aparecem como "Windows PowerShell") e versões prontas para
baixar, sem precisar do Rust.

## O que entra
1. **Instalador por usuário** (`MonitorPrecos-Setup-x.y.z.exe`, feito com Inno Setup):
   - Instala em `%LOCALAPPDATA%\Programs\Monitor de Preços`, sem pedir administrador.
   - Atalho no menu Iniciar (e na área de trabalho, opcional) com o ícone azul.
   - O atalho registra a identidade do app no Windows: as notificações passam a mostrar
     "Monitor de Preços" com o ícone, e clicar nelas abre o app.
   - Atualizar = rodar o instalador da versão nova por cima (fecha o app antes).
   - Desinstalar pelo Windows; os dados ficam, a menos que a pessoa marque "apagar meus
     dados".
2. **Onde ficam os dados:**
   - Instalado: `%LOCALAPPDATA%\Monitor de Preços\` (banco, fotos, exportados).
   - Modo portátil continua: se existir a pasta `dados` ao lado do .exe (como em
     `C:\teste-mp`), o app usa ela. Assim nada do que já existe se perde.
   - Na primeira abertura instalada, se não houver banco, o app oferece copiar um banco
     existente (escolhendo a pasta), por exemplo o de `C:\teste-mp\dados`.
3. **Versões pelo GitHub Actions:** botão "Run workflow" com o número da versão gera uma
   Release (privada, no repositório) com o instalador e o .exe portátil. A versão aparece
   no app (Ajustes → "Sobre").
4. **"Sobre" nos Ajustes:** versão, pasta dos dados (com botão para abrir no Explorer).

## Regras
- Nada de dados pessoais no instalador nem no repositório (CEP, banco, coordenadas).
- O app continua funcionando sem instalar (portátil).
- Linha de comando igual.

## Não faz parte
- Atualização automática: o repositório é privado, então o app não consegue ver as
  versões novas sozinho sem guardar uma senha do GitHub. Fica para quando/se o projeto
  for público.
- Assinatura digital do .exe (custa um certificado pago; sem ela o Windows mostra o aviso
  "editor desconhecido" na primeira vez).

## Como faço
- Inno Setup instalado no runner do GitHub (`choco install innosetup`), script `.iss` no
  repositório. Nenhuma dependência nova no Rust.
- Identidade das notificações: AppUserModelID `AlexLucs.MonitorPrecos` gravado no atalho
  pelo Inno Setup e usado pelo `tauri-winrt-notification` quando o app está instalado
  (portátil continua como hoje).

## Deixado para quem implementa
Textos do instalador, imagem lateral do assistente (usa o ícone).
