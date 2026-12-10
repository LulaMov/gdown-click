# gdown-click

[English](README.md) · **Português**

Aplicativo desktop nativo construído com **Tauri v2 + Rust + React** para baixar pastas e arquivos do Google Drive usando o [gdown](https://github.com/wkentaro/gdown). Não precisa de servidor Python rodando em segundo plano: todo o motor de fila, durabilidade de processos, cookies e ponte com a extensão do navegador roda em Rust dentro de um único bundle `.app`.

- **Colar link público (`⌘V` / `⌘N`)** → escolher a pasta no seletor nativo (`NSOpenPanel`) → baixar (`--no-cookies`).
- **Pasta privada** → clique no ícone do **gdown-click** no Brave/Chrome: a extensão envia o link **+ os cookies da sua sessão** pelo Native Messaging Host em Rust direto para o app.
- **Métricas completas por download**: tamanho total, quanto já baixou, quanto falta, contagem de arquivos (`X/Y arquivos`), %, velocidade e tempo restante — com **Pausar / Retomar / Reiniciar / Cancelar / Mostrar no Finder**.
- **Barra inferior minimizável "Mostrar Log"**: console unificado em tempo real de todos os processos com filtro por job, redimensionamento de altura, copiar e limpar, além do visualizador de log bruto individual.
- **Integração macOS**: sidebar translúcida (`window-vibrancy`), titlebar integrada, tema Claro/Escuro automático do sistema, ícone na Menu Bar / System Tray com progresso, menus nativos (`⌘N`, `⌘,`, `⌘⇧V`) e menu de contexto com clique direito.
- **Interface bilíngue**: Inglês e Português (`EN` / `PT-BR`).

A extensão Chromium (`extension/`) é **opcional**: serve apenas para enviar links privados + cookies da conta logada com um clique.

![Janela principal do gdown-click](docs/screenshot-pt-BR.png)

*Fila em tempo real com tamanho / baixado / falta, velocidade e ETA por job, console de log
unificado e ícone na barra de menus. O screenshot usa dados fictícios de demonstração.*

---

## Requisitos

- **macOS 11+** (Apple Silicon ou Intel). O core em Rust (`crates/gdown-core` + `crates/gdown-click-host`) e o frontend Tauri v2 já estão estruturados para builds futuros em Windows e Linux.
- **Não precisa de Python.** O `.app` embute um CPython standalone (`Contents/Resources/python`) junto com os wheels do `gdown` e cria o próprio venv na primeira execução — offline.
- **Para compilar do código-fonte**: Rust (`rustup` / `cargo`), Node.js 20+ e Xcode Command Line Tools.

---

## Instalação

### DMG autossuficiente

Arraste o **gdown-click.app** para `/Applications`. Não há mais nada para rodar: na primeira abertura o app

1. cria `~/.local/share/gdown-click/venv` a partir do Python que vem **dentro do bundle**,
2. instala o `gdown` dos wheels embutidos (sem rede; só cai no PyPI se os wheels faltarem),
3. registra o Native Messaging Host do Brave/Chrome em `~/Library/Application Support/…/NativeMessagingHosts/`,
4. e pede as permissões do macOS que precisa (notificações + dados do navegador).

O progresso aparece numa janela que só surge nessa primeira execução; **Ajustes → Avançado → Reinstalar gdown** repete o processo quando quiser (recria o venv a partir do bundle). Se você mover o app de pasta, a próxima abertura recria o venv automaticamente, porque o interpretador vive dentro do bundle.

A assinatura é **ad-hoc, sem notarização**: em outro Mac, use botão direito → **Abrir** na primeira vez.

### Compilar e instalar do código-fonte

```bash
./install.sh
```

O script confere o venv do `gdown` (quem cria é o app), compila o `gdown-click.app` (com o `gdown-click-host` e o runtime Python embutidos), instala em `~/Applications/gdown-click.app`, registra o Native Messaging Host (`com.lulamov.gdownhost`) no Brave e no Google Chrome e cria a configuração padrão em `~/.config/gdown-click/config.json` (preservando o que já existe).

Para carregar a extensão em `brave://extensions` ou `chrome://extensions`:
1. Ative o **Modo do desenvolvedor** (*Developer mode*).
2. Clique em **Carregar sem compactação** (*Load unpacked*) → selecione a pasta `extension/`.
3. Confirme que o ID da extensão é `khhjlgempgpjlegjiinfjnodkknjodcd`.

### Gerar instalador DMG

```bash
./scripts/build-dmg.sh
# → dist/gdown-click-3.1.0.dmg
```

O `scripts/fetch-runtime.sh` (chamado pelo build do app/DMG) baixa o CPython standalone
(`PY_VERSION`/`PBS_TAG`) e os wheels do `gdown` (`GDOWN_VERSION`) para `vendor/`; os dois entram
no bundle e **não** são versionados no git.

### Empacotar a extensão

```bash
./scripts/build-extension.sh
```

Gera `dist/gdown-click-extension-<versão>.zip` (Chrome Web Store) e `dist/gdown-click-extension-<versão>-dev.zip` (uso local).

---

## Durabilidade dos Downloads

| Evento | O que acontece com os downloads ativos |
| :--- | :--- |
| Minimizar janela | Tudo continua rodando normalmente; o progresso aparece no ícone da Menu Bar. |
| Sair do app (`⌘Q`) | O app encerra de forma limpa **sem matar os processos `gdown` em andamento**, que continuam gravando direto em `~/.config/gdown-click/logs/<id>.log`. |
| Reabrir o app | O `gdown-core` **re-adota** automaticamente o PID vivo + log do `gdown`; Pausar / Retomar / Cancelar continuam funcionando. |
| Queda de rede ou falha | Tenta novamente até `tries` vezes (aguardando `wait_secs`), ou retoma ao abrir o app com `--continue` se `auto_resume` estiver ativo. |

---

## Permissões no macOS

Baixar com a sua sessão do Google significa ler o banco de cookies dentro da pasta de dados
de outro app (`~/Library/Application Support/BraveSoftware/…`). O macOS bloqueia isso pelo TCC
e o gdown mostra o erro enganoso `could not find brave cookies database`.

**Ajustes → Permissões** mostra o que o app consegue ler de fato e abre o painel certo dos
Ajustes do Sistema. O mesmo painel aparece automaticamente na primeira abertura (configuração
única, guardada em `config.json` como `onboarded`), para uma instalação nova liberar as duas
permissões antes do primeiro download:

- **Acesso Total ao Disco** — a solução mais confiável. Arraste o `gdown-click.app` para a
  lista (o botão **Mostrar app no Finder** fica ali), autorize e reabra o app.
- **Dados de outros apps** — no macOS 14+ a mesma leitura pode abrir o diálogo *“o
  gdown-click gostaria de acessar dados de outros apps”*. Escolha **Permitir**; o app inclui
  `NSAppDataUsageDescription` para explicar o motivo no diálogo.
- **Notificações** — peça a permissão e envie uma notificação de teste nessa aba. Downloads
  concluídos e com erro passam a mostrar banner (liga/desliga em Ajustes → Downloads).

Prefere não dar permissão? Clique no botão do gdown-click no Brave/Chrome: a extensão envia os
cookies da sessão pelo host nativo e a pasta privada baixa sem Acesso Total ao Disco.

---

## Configuração e Arquivos Locais

Todos os dados ficam em `~/.config/gdown-click/` (ou em `GDOWN_CLICK_HOME`):

- `config.json`: pasta padrão, tentativas (`tries`, `wait_secs`, `timeout`), caminho customizado do `gdown`, porta local da ponte da extensão (padrão `8765`), `focus_on_request`, `auto_resume`, `cookies_from_browser` e `notifications`.
- `jobs.json`: histórico e estado da fila de downloads.
- `logs/<job-id>.log`: saída bruta do `gdown` de cada job.
- `cookies/<job-id>.txt`: cookies Netscape por job (permissão `0600` no Unix, apagados ao remover o job). Links públicos usam sempre `--no-cookies`.

---

## Arquitetura

```text
crates/gdown-core/        Core multiplataforma em Rust: fila sequencial, spawn desacoplado em process
                          group, re-adoção de PID órfão, parser tqdm/bytes, buffer de log unificado,
                          gravação de cookies Netscape e persistência JSON atômica.
crates/gdown-click-host/  Chrome Native Messaging Host em Rust (JSON com prefixo u32 LE via stdio):
                          abre o gdown-click.app se fechado e entrega pedidos em 127.0.0.1:8765.
src-tauri/                Camada Tauri v2: window-vibrancy macOS, menus e atalhos nativos, System Tray,
                          commands (NSOpenPanel nativo e revelar no Finder) e bridge HTTP axum embutida.
src/                      Frontend React + TypeScript + Tailwind CSS v4 seguindo as Apple macOS HIG.
extension/                Extensão Chromium Manifest V3 (envia URL do Drive + título + cookies).
```

---

## Desenvolvimento e Testes

```bash
npm run tauri dev          # janela de desenvolvimento com hot reload
npm run build              # checagem TypeScript + build Vite
cargo test --workspace     # testes unitários, protocolo do host, bridge HTTP e integração fake_gdown
```

---

## Licença

MIT — veja [LICENSE](LICENSE).
