# Módulos do archr-launcher

Um **módulo** é um programa externo que o launcher inicia isolado e com quem
conversa por JSON. O módulo **declara** no `module.toml` o que acrescenta
(bloco no Start, item no menu Y, página em Configurações, eventos que quer
receber) e o launcher desenha tudo com os próprios componentes. O módulo nunca
desenha pixels, nunca lê o controle e nunca roda como root.

Este guia descreve a **API 6**. Módulos com `api_version` de 1 a 3
continuam rodando; as permissões `config_write`, `hooks`, `system` e `launch`
exigem `api_version = 2`; o `cpu-tune` e a página de detalhe exigem
`api_version = 3` (seção 9); o app com telas próprias e a permissão `install`
exigem `api_version = 4` (seção 10); os apps do sistema, como o Arquivos, exigem `api_version = 5` (seção 11); a pasta própria nas ROMs (`roms_folder`) exige `api_version = 6` (seção 12). A especificação completa das fases 2 e 3 (ameaças,
mitigações, o que ainda aguarda) está em
`docs/superpowers/specs/2026-10-29-modulos-fases-2-3.md`. Linguagens garantidas na imagem:
**sh/bash + `jq`** e **binários aarch64**. Python pode existir na imagem, mas
um módulo não pode depender dele (`runtime = "python3"` é recusado).

Exemplos completos e funcionando: `examples/modules/bateria-detalhada`
(daemon) e `examples/modules/perfil-cpu` (oneshot), publicados na Loja como
`archr-linux/archr-module-bateria-detalhada` e
`archr-linux/archr-module-perfil-cpu`; `examples/modules/ajuste-cpu`
(API 3, o módulo oficial de ajuste automático de CPU, publicado como
`archr-linux/archr-module-ajuste-cpu`); e
`examples/modules/catalogo-demo` (API 4, um app com telas próprias, sem rede).

## 1. Pacote

```
<id>/
  module.toml          obrigatório
  main.sh | bin/<binário>
  locales/en.toml      obrigatório; pt_BR.toml, es.toml, ru.toml recomendados
  icons/<nome>.svg     SVGs Lucide 0.468.0 sem modificação, só os usados
  preview.png          640×480, mostrado na Loja
  LICENSE
  README.md
```

A pasta tem o nome do `id`. Conferir à mão:

```
archr-launcher --check-module examples/modules/bateria-detalhada
```

Sai com código ≠ 0 e a lista de problemas; avisos (chaves desconhecidas,
tipos errados) aparecem mas não impedem.

## 2. Manifesto (`module.toml`)

```toml
id = "bateria-detalhada"        # [a-z0-9-]{3,40}, único no aparelho
version = "1.0.0"               # x.y.z
api_version = 4                 # de 1 a 6
min_launcher = "0.1.0"          # opcional; versão do pacote do launcher (hoje 0.27.2), não a do sistema
name = "@name"                  # texto, "@chave" do locales/, ou tabela por idioma
description = "@description"
author = "Fulano <fulano@exemplo.org>"
license = "MIT"
homepage = "https://github.com/fulano/archr-bateria"
icon = "battery-full"           # nome Lucide; o SVG vem em icons/

[run]
runtime = "bash"                # "sh" | "bash" | "native"
entry = "main.sh"               # caminho dentro do módulo
mode = "daemon"                 # "daemon" | "oneshot"

[limits]
memory_mb = 16                  # padrão 32, entre 8 e 64

[permissions]                   # ausente = negado
# net = true
# read = ["roms"]
# config_read = ["system.language"]
# config_write = ["system.cpugovernor"]   # API 2
# hooks = ["launch"]                      # API 2
# system = ["cpu-profile"]                # API 2
# launch = true                           # API 2
# install = ["gb", "ports"]               # API 4
# roms_folder = true                      # API 6

[[hooks]]
event = "focus.game"
```

**Erros fatais** (o módulo não roda): `id`, `version`, `api_version`, `[run]`
inválidos; permissão desconhecida ou ainda não disponível; mais de 48 linhas
de página; ícone que não é um SVG Lucide intacto; falta de `locales/en.toml`.
Todo o resto inválido vira aviso e o campo é ignorado.

`name` e `description` em tabela por idioma (`{ en = "...", pt_BR = "..." }`)
aparecem já na Loja, antes da instalação, no idioma do launcher (ou em `en`;
a Loja acompanha a troca de idioma); com `@chave` a Loja mostra o nome do
repositório até o módulo estar instalado.

### 2.1 Pontos de extensão

**Bloco no Start** (até 2 por módulo, 4 no total; a fileira rola quando não cabe):

```toml
[[start.tiles]]
id = "bateria"
label = "@tile"
icon = "battery-full"           # opcional; padrão: o ícone do módulo
open = "main"                   # abre a página "main" em Configurações
# action = "atualizar"          # ou envia action.invoke
```

O bloco mostra um valor ao vivo embaixo do título quando o módulo manda
`ui.update` para `tile:<id>`.

**Atalho no Start** (`[[start.shortcuts]]`, mesmos campos; 1 por módulo, 2 no
total), na lista de Configurações › Aparência › **Itens do menu Start**, logo
depois do Wi-Fi. A fileira mostra no máximo 8 atalhos e os 8 do launcher já a
enchem: o atalho do módulo entra oculto na lista e aparece quando o usuário o
liga ali (ocultando outro). Quem já arrumou a fileira e tem lugar sobrando vê
o atalho de um módulo novo direto. O rótulo aparece embaixo da fileira quando
o atalho tem o foco.

**Widget no Start** (`[[start.widgets]]`, mesmos campos; 1 por módulo, 2 no
total): um bloco 2×1 entre os blocos e os atalhos, com o ícone e o nome do
módulo, o valor grande, um texto ao lado e uma barra. O módulo manda
`ui.update` para `widget:<id>` com `value`, `detail` e `progress` (0–100). A
posição e o tamanho vêm do tema (`start_widgets`, ver `docs/temas.md`); ↑↓
chegam a ele, A abre a página ou envia a ação.

**Item no menu Y** (1 por módulo, 3 no total), antes de Suspender:

```toml
[[quick]]
id = "sugerir"
label = "@quick.suggest"
context = "game"                # "game" | "system"
systems = ["n64", "psp"]        # opcional; vazio = todos
action = "sugerir"
```

A ação recebe `context = {system, game_key, rom}` (jogo) ou `{system}`.

**Páginas em Configurações** (até 8 páginas, 48 linhas no total). Ficam em
Configurações › Sistema › Módulos › <módulo>. O layout é o de todas as páginas
de Configurações (fixo); o tema muda só cores, fontes e ícones.

```toml
[[settings.pages]]
id = "main"
title = "@title"

[[settings.pages.rows]]
type = "toggle"
key = "watts"
label = "@row.watts"
subtitle = "@row.watts_sub"     # opcional
section = "@section.options"    # opcional: cabeçalho acima da linha
default = true
```

| `type` | comportamento | campos |
|---|---|---|
| `toggle` | interruptor | `key`, `default` (bool) |
| `check` | caixa marcada com A | `key`, `default` (bool) |
| `value` | ‹ › entre escolhas | `key`, `choices`, `labels`, `default`; API 3: `choices = []` (as escolhas vêm do módulo, seção 9.2), `action` + `action_label` (A), `alt_action` + `alt_label` (X) |
| `slider` | ‹ › numérico (vira um `value` com os passos) | `key`, `min`, `max`, `step`, `default` |
| `action` | A envia `action.invoke`; mostra "…" até a resposta | `action`, `confirm` (pergunta opcional) |
| `text` | só leitura; valor vem de `ui.update` para `row:<id>` | `id`, `value` inicial |
| `keyboard` | abre o teclado do launcher | `key`, `max` (≤ 64), `secret` |
| `progress` | título, texto à direita e barra; tudo de `ui.update` para `row:<id>` (`value`, `progress` 0–100) | `id` |
| `page` (API 3) | A abre outra página do módulo; B volta | `page` (o `id` da página), `label`, `subtitle` |
| `list` | linhas que o módulo manda: `ui.update` para `row:<id>` com `items: [{id, title, subtitle?, value?, action?}]` (até 20); A numa linha com `id` e `action` envia `action.invoke` com `context: {item: "<id>"}` (o id, não a posição: a lista pode mudar entre o desenho e o botão) | `id` |

**Linha Módulos na biblioteca.** Todo módulo ligado (permitido e pronto) que
tem página em Configurações entra numa linha "Módulos" da biblioteca, depois
de Tools, com a contagem à direita, e funciona como um sistema: a lista (ou a
grade, no tema que a usa) traz um módulo por linha, com o ícone (`icon` do
manifesto), versão, origem, autor e descrição. A abre a primeira página do
módulo direto (a mesma de Configurações › Sistema › Módulos › Y › Abrir) e B
nela volta para a lista; Y abre os detalhes do módulo em Configurações, onde
ele é desligado ou removido. Módulos com app (API 4, seção 10) ficam de fora:
o app já tem a própria linha. Sem nenhum módulo assim, a linha não aparece,
nem nos chips da grade nem nas prateleiras.

Os valores são do launcher (um dono por chave): ele grava
`/storage/.config/archr-launcher/module-settings/<id>.json` de forma atômica.
O módulo lê esse arquivo (`ARCHR_MODULE_SETTINGS`), nunca escreve nele; toggles e
checks viram booleanos, sliders viram números, o resto texto.

Linhas `keyboard` com `secret = true` ficam fora desse arquivo: vão para
`module-settings/<id>.secret.json` (`ARCHR_MODULE_SECRETS`), modo 0600, do
usuário do próprio módulo. O valor também chega no `initialize` e no
`settings.changed`, pelo stdin; nunca em argumento de processo nem no log.

### 2.2 Permissões

| permissão | efeito | texto ao usuário |
|---|---|---|
| (nenhuma) | só a própria pasta, `/sys` e `/proc` para leitura | "Sem acesso especial" |
| `net = true` | rede liberada (sem ela: `PrivateNetwork`) | "Rede · Acessa a internet" (âmbar) |
| `read = ["roms", "bios", "screenshots"]` | `/storage/roms`, `/storage/roms/bios`, `/storage/roms/screenshots` só leitura | "Lê suas ROMs" … (âmbar junto com `net`) |
| `config_read = [...]` | `config.get` só das chaves listadas | "Lê ajustes" |
| `config_write = [...]` | `config.set` só das chaves listadas, valores conferidos (API 2) | "Muda ajustes" (âmbar) |
| `hooks = ["launch"]` | recebe `launch.before` antes de cada jogo (API 2) | "Vê cada jogo que você abre" |
| `system = ["cpu-profile"]` | em `launch.before`, pode escolher o governador daquela abertura (API 2) | "Escolhe o perfil de CPU de um jogo" |
| `system = ["cpu-tune"]` | em `launch.before`, pode escolher o teto de CPU daquela abertura; recebe a medida do jogo no `game.ended` (API 3) | "Ajusta a CPU de cada jogo" |
| `system = ["perf-limits"]` | `system.call` define o teto de CPU e de GPU de todos os jogos, mantido ao reiniciar, e roda o benchmark de GPU (API 3; seção 9.3) | "Limita os clocks da CPU e da GPU" (âmbar) |
| `system = ["boot-tuning"]` | `system.call` muda as tensões da CPU e da GPU (no RK3326 a da CPU na hora, a partir do launcher 0.22.0), com volta automática às de fábrica, e testa um undervolt mais fundo passo a passo (API 3; seção 9.4) | "Muda as tensões da CPU e da GPU" (âmbar) |
| `system = ["ddr-speed"]` | `system.call` lê e muda a velocidade da RAM, na hora, e testa a velocidade experimental (API 3; seção 9.5; launcher 0.22.0) | "Muda a velocidade da RAM" (âmbar) |
| `system = ["refresh-rate"]` | `system.call` lê as taxas de atualização da tela e pede ao usuário para trocar; sem resposta em 10 s a tela volta (API 3; seção 9.6; launcher 0.24.0) | "Muda a taxa de atualização da tela" |
| `system = ["brightness"]` | `system.call` muda o brilho, 10–100 % (API 2) | "Muda o brilho da tela" |
| `system = ["volume"]` | `system.call` muda o volume, 0–100 % (API 2) | "Muda o volume" |
| `system = ["wifi"]` | `system.call` liga ou desliga o Wi-Fi (API 2) | "Liga e desliga o Wi-Fi" (âmbar) |
| `system = ["screenshot"]` | `system.call` tira uma captura da tela do launcher (API 2) | "Tira capturas da tela do launcher" |
| `launch = true` | `game.launch` logo após o usuário escolher uma ação do módulo (API 2) | "Abre jogos" |
| `install = ["gb", ...]` | `rom.install`/`rom.list`/`rom.remove` nesses sistemas, `port.*` com `"ports"`, só para o que o próprio módulo instalou (API 4) | "Instala jogos em: Game Boy, …, Ports (PortMaster)" (âmbar) |
| `[app]` | um item próprio no carrossel e telas do módulo (API 4) | "Tem telas próprias" |
| `roms_folder = true` | `/storage/roms/<id>/` própria e gravável, criada antes de o módulo rodar e vista pelo PC (Samba, HTTP); o resto das ROMs segue como `read` diz (API 6; seção 12) | "Tem uma pasta própria nas ROMs, que o PC também vê" (âmbar junto com `net`) |
| `files = true` | só com `runtime = "system"`: o app do sistema lê e escreve nos seus arquivos, com as regras dele (API 5; seção 11) | "Lê, muda e apaga todos os seus arquivos; roda como o sistema" (âmbar) |

As permissões em âmbar aparecem primeiro na lista.

Chaves aceitas em `config_read`: `system.language`, `system.timezone`,
`system.cpugovernor`, `system.hostname`, `global.netplay.nickname`,
`global.retroachievements`, `audio.volume`, `display.brightness`. Senhas,
tokens e chaves de Wi-Fi **nunca**.

Chaves aceitas em `config_write`, com os valores que passam:

| chave | valores |
|---|---|
| `system.cpugovernor` | `performance`, `ondemand`, `schedutil`, `powersave` (o `runemu.sh` executa o valor; nada mais passa) |
| `global.netplay.nickname` | `[A-Za-z0-9 _.]`, 1 a 32 caracteres |

Mesmo com `roms`, `/storage/roms/backup` (backups do `backuptool`, com o
`system.cfg` e suas senhas) e `/storage/roms/backups` (chaves de pareamento
Bluetooth) ficam inacessíveis (`InaccessiblePaths`).

Reservada (pedir hoje bloqueia o módulo): `write`, que espera o teste das ACLs
no aparelho.

O usuário vê as permissões antes de instalar ("Permitir e instalar"). Um
módulo copiado à mão aparece desligado com "Aguardando sua permissão" e a mesma
tela no primeiro uso. Se uma atualização pede permissões novas, a Loja mostra só
as novas e pede consentimento outra vez; sem consentimento para tudo o que pede,
o módulo não roda.

## 3. Execução

Cada processo roda com `systemd-run --pipe` numa unidade própria. O que vale
hoje na imagem:

- **Usuário do próprio módulo:** um uid (igual ao gid) por id, de 60600 a
  61099, dado na primeira vez que o launcher vê o módulo e guardado em
  `modules.toml` (`[uids]`); remover o módulo com os dados libera o uid. O
  launcher escreve o registro do usuário (`archr-mod-<uid>`) em `/run/userdb`,
  que o nss-systemd lê, porque o systemd 255 recusa `User=` numérico sem
  usuário conhecido. Um módulo não lê o `/proc`, o ambiente, os arquivos nem
  os sinais de outro: `ProtectProc=invisible` esconde processos de outros
  uids, e `PrivateUsers=yes` mostra todo uid que não seja root ou o dele como
  `nobody` (`PrivatePIDs=` só existe a partir do systemd 257). Sem root e sem
  capabilities (`NoNewPrivileges`, conjunto de capabilities vazio).
- **Sistema de arquivos protegido:** `ProtectSystem=strict`, `ProtectHome`,
  `PrivateTmp`, `PrivateDevices`, `ProtectKernelTunables`/`Modules`/`Logs`,
  `ProtectControlGroups`, `ProtectClock`, `ProtectHostname`;
  `TemporaryFileSystem=/storage:ro` esconde toda a partição do usuário e só
  volta a pasta do módulo (de root, só leitura), `module-data/<id>` (gravável,
  é o `HOME`; 0700, do uid do módulo), os arquivos de ajustes e de segredos
  (só leitura) e as pastas que `read` libera; `/run/dbus` e os sockets do
  userdbd (`/run/systemd/userdb`) ficam inacessíveis (nenhum módulo fala com
  os serviços do sistema).
- **Rede só com `net`:** sem `net`, `PrivateNetwork=yes` (o módulo só tem um
  loopback dele). Com `net`, nada em `localhost` (`IPAddressDeny=localhost`),
  exceto o stub de DNS do systemd-resolved (`127.0.0.53`/`.54`) quando o
  `resolv.conf` aponta para ele (um `resolv.conf` com `127.0.0.1` ou `::1`
  deixa o módulo sem DNS), e nenhum endereço do próprio aparelho (o IP do
  Wi-Fi ou do cabo USB, mesmo depois de um DHCP novo): o
  `archr-modules-firewall` da imagem recusa destino local para os uids
  60600–61099, e o launcher só dá rede a um módulo depois de ver
  `/run/archr/modules-firewall`.
- **Permissões declaradas:** tudo além disso (ler ROMs, ajustes, ações do
  sistema, abrir jogos) passa pelo launcher e só com a permissão do
  manifesto que o usuário aceitou (seção 2.2).
- **Recursos:** `MemoryMax`, `MemorySwapMax=0`, `TasksMax=16`,
  `CPUWeight=20`, `IOWeight=20`, `Nice=10`.
- **Selo da Loja:** só com a lista revisada assinada pela chave do projeto
  (seção 8); o selo diz que o projeto leu aquele pacote, não muda o
  isolamento.

**Filtro de chamadas do sistema:** `SystemCallFilter=@system-service`,
`SystemCallArchitectures=native` e `RestrictAddressFamilies` (só `AF_UNIX`, ou
`AF_UNIX`/`AF_INET`/`AF_INET6` com `net`) dependem de seccomp. O launcher
consulta `systemctl --version` por até três segundos. Se a resposta for
inconclusiva, testa a propriedade em uma unidade com `true` antes de iniciar o
módulo. Só guarda respostas conclusivas. Na dúvida mantém os filtros e tenta
de novo no próximo início. **O systemd da imagem do ArcherOS hoje é compilado sem seccomp**:
esses três ficam de fora, e `LockPersonality`, `RestrictNamespaces` e
`RestrictSUIDSGID` são aceitos mas não têm efeito. O isolamento real é o da
lista acima.

Para ver a saída de erro no aparelho: `journalctl -u 'archr-mod-<id>*'`.

| modo | vida | uso |
|---|---|---|
| `oneshot` | um processo por mensagem: 1 linha entra, termina | ações do usuário, eventos raros |
| `daemon` | um processo enquanto o launcher está na tela | valores ao vivo, eventos de foco |

- Iniciar um processo custa ~190 ms no R36S. Por isso eventos de foco só vão
  para **daemons**.
- Daemons sobem um por vez, depois do primeiro quadro, ~2 s após o início.
  No máximo **3 daemons** ligados; o quarto é recusado com aviso. O processo
  de um app (API 4) não conta: só vive com o app aberto (seção 10).
- **Nenhum módulo roda durante um jogo.** Antes de entregar a tela ao jogo o
  launcher manda `game.started`, depois `shutdown`, espera 500 ms e mata o
  que restou. Quando o launcher volta, o daemon recebe `game.ended`.
- Fim do stdin (EOF) = sair.

### Falhas

Contam como falha: tempo esgotado, JSON inválido, saída com erro ≠ 0, morrer
antes de responder, parar de ler o stdin. **3 falhas em 10 min desligam o
módulo** com o aviso "O módulo X foi desligado porque parou de responder"; o
usuário religa em Configurações › Sistema › Módulos. Daemon que cai é reiniciado depois
de 1 s, 5 s e 30 s. Se a versão que falha acabou de ser atualizada pela Loja, a
versão anterior volta sozinha.

Tempos limite: `initialize` 10 s; `action.invoke` 1 s (daemon); um oneshot
inteiro 2 s.

## 4. Protocolo

JSON-RPC 2.0, um objeto por linha (UTF-8, `\n`, até 64 KiB) no stdin/stdout.
Stderr é log (as primeiras linhas vão ao log do launcher; o resto ao journal).
Toda mensagem tem `"jsonrpc": "2.0"`.

### Ambiente

`HOME` e `ARCHR_MODULE_DATA` (pasta gravável), `ARCHR_MODULE_DIR` (código, só
leitura), `ARCHR_MODULE_SETTINGS` (JSON dos ajustes), `ARCHR_MODULE_SECRETS`
(JSON das linhas `secret`; ausente sem elas), `ARCHR_MODULE_ROMS` (a pasta
própria nas ROMs, só com `roms_folder`), `ARCHR_MODULE_ID`,
`ARCHR_API_VERSION`, `ARCHR_LAUNCHER_VERSION`, `ARCHR_LANG`, `ARCHR_DEVICE`.

### Launcher → módulo, pedidos (têm `id`, exigem resposta)

| método | params | result |
|---|---|---|
| `initialize` (só daemon) | `{api_version, launcher_version, language, device, settings, permissions, capabilities}` | `{"ready": true}` |
| `action.invoke` | `{action, context: {system?, game_key?, rom?}}`; de um item de `list`, `context: {item}`; de A ou X numa linha `value` (API 3), `context: {key, value}` | `{}` |
| `shutdown` (só daemon) | `{}` | `{}`, e sair |
| `launch.before` (só daemon, com `hooks = ["launch"]`) | `{game: {system, game_key, name}}` | `{"decision": "allow"}` ou `{"decision": "modify", "changes": {"governor": "<g>"}}` |

`launch.before`: todas as respostas juntas têm **300 ms**; quem atrasa vale como
`allow` naquela abertura (o jogo nunca espera); 3 atrasos seguidos contam uma
falha. Não há `deny`: um módulo não
impede o usuário de jogar. `changes.governor` só vale com
`system = ["cpu-profile"]` e um dos quatro governadores; o launcher passa
`--governor=<g>` ao `runemu.sh` só naquela execução, sem mudar o ajuste do
usuário. Se dois módulos escolhem, vale o primeiro em ordem de `id`. Netplay e
Moonlight não perguntam.

### Launcher → módulo, eventos (sem `id`)

`{"jsonrpc":"2.0","method":"event","params":{"name":"focus.game","data":{...}}}`,
só para quem assinou em `[[hooks]]`:

| evento | data | para |
|---|---|---|
| `launcher.started` | `{cold}` (`false` na volta de um jogo) | daemon e oneshot |
| `game.ended` | `{game:{system, game_key, name}, exit_code, seconds}` | daemon e oneshot |
| `game.started` | `{game:{system, game_key, name}}` | daemon e oneshot (o processo para logo depois) |
| `focus.system` | `{system}`, após 400 ms parado | só daemon |
| `focus.game` | `{system, game_key, name}`, após 400 ms parado | só daemon |
| `settings.changed` | `{key, value}` | daemon (sempre, sem assinar) |

### Módulo → launcher

| método | tipo | params |
|---|---|---|
| `ui.update` | notificação | `{target: "tile:<id>" \| "shortcut:<id>" \| "widget:<id>" \| "row:<id>" \| "quick:<id>", value?: texto ou {key, args}, detail?: texto, progress?: 0–100, items?: [...], hidden?: bool}`; numa linha `value`, `row:<key>` com `choices?`, `labels?`, `value?`, `badge?`, `tone?`, `subtitle?`, `hidden?` (API 3, seção 9.2) |
| `ui.notify` | notificação | `{text: texto ou {key,args}}` ou `{key, args}`; faixa de aviso, no máx. 1 a cada 10 s |
| `log` | notificação | `{level: "info" \| "error", message}` |
| `settings.set` | pedido | `{key, value}`, só chaves declaradas no manifesto → `{}` |
| `config.get` | pedido | `{key}`, só com `config_read` → `{value}` (`null` se ausente) |
| `config.set` | pedido | `{key, value}`, só com `config_write` e valor aceito → `{}`; valor igual ao atual não grava nem conta; 1 por segundo e 10 por hora (`-32003`) |
| `game.launch` | pedido | `{system, game_key}`, só com `launch` → `{}` |
| `system.call` | pedido | `{name, value?}`, só com a ação em `system` → `{}` quando o script terminou bem, `-32000` se falhou |

`system.call`, ações e valores (lista fechada; o launcher chama o script dono
de cada uma, com tempo limite de 15 s, nunca um comando do módulo):

| `name` | `value` | o que roda | limite |
|---|---|---|---|
| `brightness` | inteiro 10–100 | `brightness set <v>` e o indicador (`archr-osd send brightness <v>`) | 1 por segundo |
| `volume` | inteiro 0–100 | `volume <v>` e o indicador (`archr-osd send volume <v>`) | 1 por segundo |
| `wifi` | `true`/`false` | `wifictl enable` / `wifictl disable`; aviso na faixa | 1 por minuto |
| `screenshot` | — | `archr-screenshot` (respeita `archr.screenshot.enabled`); aviso na faixa; recusado (`-32001`) com um teclado aberto | 1 a cada 10 s |
| `cpu_max` (`perf-limits`) | kHz de `cpu.opps`, ou `0` para tirar o teto | `archr-perf-limits cpu <kHz\|default>` | 1 por segundo |
| `gpu_max` (`perf-limits`) | Hz de `gpu.opps`, ou `0` para tirar o teto | `archr-perf-limits gpu <Hz\|default>` | 1 por segundo |
| `gpu_bench` (`perf-limits`) | — | `archr-perf-limits gpu-bench`; a resposta traz `{"output": "result score=<n>"}` | 1 a cada 30 s |
| `tuning_status` (`boot-tuning`) | — | `archr-boot-tuning brief`; a resposta traz a tabela de passos (até 600 bytes) | 1 por segundo |
| `tuning_set` (`boot-tuning`) | `{table: "cpu" \| "gpu", mhz, uv}`, `uv` em passos de 12500 ou 0 | `archr-boot-tuning set <tabela> <MHz> <uV>` | 1 por segundo |
| `cpu_offset` (`boot-tuning`) | µV de `boot_tuning.cpu_offset_uv`, em passos de 12500 | `archr-boot-tuning offset cpu <uV>` | 1 a cada 5 s |
| `tuning_reset` (`boot-tuning`) | — | `archr-boot-tuning reset` | 1 a cada 5 s |
| `refresh_status` (`refresh-rate`) | — | `archr-refresh-rate status`; a resposta traz `{"output": "<em uso> <própria da tela> <taxa,taxa,…>"}`, em Hz | 1 por segundo |
| `refresh_rate` (`refresh-rate`) | uma das taxas da lista, como texto (`"59.728"`) | o launcher troca a taxa e pergunta "Manter?"; recusado (`-32001`) sem uma página das Configurações aberta | 1 a cada 5 s |

Nada disso roda durante um jogo: nenhum módulo roda enquanto o jogo tem a
tela, então não há como pedir (o brilho e o volume do jogo continuam nas
teclas do aparelho e no indicador, como sempre). O brilho nunca fica abaixo de
10 % para a tela não parecer desligada; o indicador mostra cada mudança de
brilho e de volume, e a faixa diz qual módulo mexeu no Wi-Fi ou tirou a
captura.

`game.launch` só vale até **5 s depois de o usuário escolher uma ação do
módulo** (bloco, atalho, item do Y, linha de ação), uma vez por escolha, e só
para jogos emulados (nunca ferramentas, ports ou coleções). O launcher abre o
jogo pelo mesmo caminho da escolha do usuário: espera gravações pendentes,
fecha Configurações, roda o `launch.before`, para todos os módulos e entrega a
tela. Se não puder (lobby aberto, outra abertura pendente, sistema ainda não
carregado), recusa e registra no log; o `{}` só confirma o recebimento.

Textos: `"@chave"` resolve no catálogo do módulo (idioma do launcher, depois
`en`); `{"key":"@st.watts","args":{"pct":87,"w":"1.9"}}` troca `{pct}` e `{w}`.
`ui.update` chega à tela no máximo 4 vezes por segundo (o launcher junta).
`hidden: true` esconde um bloco, atalho ou item até um `hidden: false`.

No **oneshot** o launcher escreve **uma** mensagem e fecha o stdin; o módulo
pode emitir notificações (`ui.update`, `ui.notify`, `log`) e, se havia `id`,
exatamente uma resposta. Não há `initialize` nem `shutdown`; os ajustes vêm de
`ARCHR_MODULE_SETTINGS`. Pedidos do módulo (`config.get`, `config.set`,
`settings.set`, `game.launch`) só funcionam em daemons.

### Erros

`error: {code, message}`: `-32700` JSON inválido, `-32600` pedido inválido,
`-32601` método desconhecido, `-32602` parâmetros inválidos, `-32001` permissão
negada, `-32002` tempo esgotado, `-32003` limite de taxa, `-32004` não
encontrado, `-32000` o launcher não conseguiu (ex.: gravar). Responda `-32601` a
métodos que não conhece (não conta como falha).

## 5. Exemplo 1 — "Bateria detalhada" (bash + jq, daemon)

Bloco no Start com porcentagem e potência; página com saúde da bateria, um
interruptor e o intervalo. Nenhuma permissão: só lê `/sys`. Arquivos completos
em `examples/modules/bateria-detalhada/`.

`module.toml` (trecho):

```toml
[run]
runtime = "bash"
entry = "main.sh"
mode = "daemon"

[[start.tiles]]
id = "bateria"
label = "@tile"
icon = "battery-full"
open = "main"

[[settings.pages]]
id = "main"
title = "@title"

[[settings.pages.rows]]
type = "text"
id = "agora"
label = "@row.now"
section = "@section.state"

[[settings.pages.rows]]
type = "toggle"
key = "watts"
label = "@row.watts"
section = "@section.options"
default = true

[[settings.pages.rows]]
type = "value"
key = "intervalo"
label = "@row.interval"
choices = ["5", "15", "30"]
labels = ["@every.5", "@every.15", "@every.30"]
default = "15"
```

`main.sh` (o essencial):

```bash
#!/bin/bash
send() { printf '%s\n' "$1"; }
reply() { send "{\"jsonrpc\":\"2.0\",\"id\":$1,\"result\":$2}"; }
load() {
    watts=$(jq -r 'if .watts == false then "false" else "true" end' "$ARCHR_MODULE_SETTINGS" 2>/dev/null)
    interval=$(jq -r '.intervalo // "15"' "$ARCHR_MODULE_SETTINGS" 2>/dev/null)
    watts=${watts:-true}; interval=${interval:-15}
}
update() { ...lê /sys/class/power_supply e envia ui.update para tile:bateria, row:agora, row:saude... }
handle() {
    eval "$(printf '%s' "$1" | jq -r '@sh "id=\(.id // "null") method=\(.method // "") name=\(.params.name // "")"')"
    case "$method" in
        initialize) load; reply "$id" '{"ready":true}'; update ;;
        event) [ "$name" = settings.changed ] && { load; update; } ;;
        action.invoke) update; reply "$id" '{}' ;;
        shutdown) reply "$id" '{}'; exit 0 ;;
        *) [ "$id" = null ] || send "{\"jsonrpc\":\"2.0\",\"id\":$id,\"error\":{\"code\":-32601,\"message\":\"$method\"}}" ;;
    esac
}
while true; do
    if IFS= read -r -t "$interval" line; then handle "$line"
    elif [ $? -gt 128 ]; then update      # passou o intervalo
    else exit 0; fi                        # EOF: o launcher saiu
done
```

Sem bateria (num PC) o módulo esconde o bloco com `hidden: true`.

## 6. Exemplo 2 — "Perfil de CPU" (sh + jq, oneshot)

Como oneshot, o módulo **sugere** o governador de CPU do sistema do jogo pelo
menu Y e mostra o governador atual numa página (preenchida no
`launcher.started`). Não pede nenhuma permissão e não muda nada. Arquivos em
`examples/modules/perfil-cpu/`.

```toml
[run]
runtime = "sh"
entry = "main.sh"
mode = "oneshot"

[[quick]]
id = "sugerir"
label = "@quick.suggest"
context = "game"
action = "sugerir"
```

```sh
#!/bin/sh
IFS= read -r msg || exit 0
eval "$(printf '%s' "$msg" | jq -r '@sh "id=\(.id // "null") method=\(.method // "") action=\(.params.action // "") system=\(.params.context.system // "")"')"
setting() {
    value=$(jq -r --arg k "$1" '.[$k] // empty' "$ARCHR_MODULE_SETTINGS" 2>/dev/null)
    printf '%s' "${value:-$2}"
}
case "$system" in
    n64|psp|dreamcast|saturn|nds|psx) governor=$(setting pesados performance) ;;
    nes|gb|gbc|gamegear|mastersystem|atari2600|pcengine) governor=$(setting leves powersave) ;;
    *) governor=schedutil ;;
esac
jq -cn --arg s "$system" --arg g "$governor" \
  '{jsonrpc:"2.0",method:"ui.notify",params:{key:("@suggest."+$g),args:{system:$s}}}'
printf '{"jsonrpc":"2.0","id":%s,"result":{}}\n' "$id"
```

**Com a API 2:** o mesmo módulo como daemon, com `api_version = 2`,
`hooks = ["launch"]` e `system = ["cpu-profile"]`, responde ao
`launch.before` com `{"decision":"modify","changes":{"governor":"performance"}}`
e o launcher passa `--governor=performance` ao `runemu.sh` só naquela
execução, sem mudar o ajuste do usuário; o item no menu Y deixa de ser
necessário.

## 7. Testar

- À mão, um oneshot:
  `echo '{"jsonrpc":"2.0","id":1,"method":"action.invoke","params":{"action":"sugerir","context":{"system":"n64"}}}' | ARCHR_MODULE_SETTINGS=/dev/null sh main.sh`
- À mão, um daemon: mande `initialize`, depois o que quiser, e feche o stdin.
- No PC com uma raiz de testes (`ARCHR_LAUNCHER_ROOT=<pasta>`), o launcher roda
  os módulos **sem sandbox** e avisa no log: só para desenvolvimento.
- No aparelho: copie a pasta para `/storage/.config/archr-launcher/modules/<id>/`
  por SSH e ligue em Configurações › Sistema › Módulos (aparece como "Local").
- Um módulo que não sobe com `status=217/USER` no `journalctl -u
  'archr-mod-<id>*'` está num sistema sem `/usr/lib/libnss_systemd.so.2`
  (imagens até 20261027): o systemd não acha o usuário do módulo.

## 8. Publicar na Loja de módulos

A Loja lista todo repositório público, não arquivado, com o tópico
**`archr-launcher-module`**. Os revisados pelo projeto ganham o selo
**Revisado pelo ArcherOS** e vêm primeiro: a lista é o `reviewed.json` da última
release de `archr-linux/archr-modules`, com repositório e digest do pacote
revisado; publicar outro pacote tira o selo até nova revisão.

A lista é **assinada**: `reviewed.json` vem com `reviewed.json.sig` (a
assinatura Ed25519 do arquivo inteiro, 64 bytes em 128 dígitos hex numa linha).
O launcher só aceita a lista com assinatura válida da chave do projeto
(`keys/archr-modules-ed25519.pub`, embutida em `REVIEW_KEY`), com `expires`
(segundos desde 1970) ainda no futuro e com `serial` maior ou igual ao último
que viu (guardado em `modules-reviewed.serial`) e ao `MIN_SERIAL` do build
(que vale mesmo num aparelho novo ou com esse arquivo apagado); sem isso,
nenhum módulo tem selo nem se atualiza sozinho, e a Loja diz por quê. A
assinatura cobre o arquivo inteiro: um `.sig` de outra lista é recusado.

```json
{"serial": 4, "expires": 1785000000, "modules": [{"repo": "dono/repo", "digest": "sha256:<hex>"}]}
```

A primeira lista (serial 1, de 2026-11-04, vence em 2027-02-02) está na
release `reviewed-1` de `archr-linux/archr-modules`; o repositório guarda
também cada `reviewed.json` publicado. A tag da release pode ter qualquer
nome (`reviewed-<serial>` por convenção): vale a última release.

Publicar uma revisão (só o mantenedor, com a chave privada fora do
repositório, em `~/.archr/archr-modules-ed25519.pem`, modo 600):

1. acrescente (ou tire, para revogar) a entrada com `repo` e o `digest` que o
   GitHub publica para o `.tar.gz` revisado (`gh release view v<versão> -R
   <repo> --json assets -q '.assets[].digest'`; confira com `sha256sum` do
   pacote que você leu), **aumente `serial`** (inteiro
   > 0) e ponha `expires` à frente (ex.: `date -d +90days +%s`); republique
   antes de vencer, senão os selos somem; a cada versão do launcher, suba
   `MIN_SERIAL` para o serial publicado;
2. `tools/sign-reviewed reviewed.json` (confere o JSON, assina, verifica a
   assinatura contra a chave pública e grava `reviewed.json.sig`);
3. publique os dois arquivos como assets de uma release nova de
   `archr-linux/archr-modules` (`gh release create reviewed-<serial>
   --latest reviewed.json reviewed.json.sig`).

A chave privada nunca vai para o GitHub, para o aparelho nem para o
repositório; quem tomar a conta `archr-linux` não consegue dar selo.

**Selo de um módulo instalado.** Nunca é guardado: é calculado de novo ao
iniciar, a cada mudança nos módulos e sempre que a Loja guarda uma lista
nova (ao listar, ao abrir um módulo ou na checagem de atualização
automática), para todos os instalados. Vale só se:

- a última lista que passou nas checagens, guardada como veio
  (`modules-reviewed.json` e `.sig`, ao lado do `modules.toml`), passa de novo
  agora: assinatura, `expires` no futuro, `serial` não menor que o último
  visto. Sem rede, vale a guardada; vencida ou inválida, nenhum selo;
- ela traz o repositório e o digest do pacote instalado (guardado no
  `modules.toml` na instalação);
- os arquivos de `modules/<id>/` ainda são os instalados: na instalação o
  launcher guarda um SHA-256 da árvore (caminhos, tipos, conteúdo) e o confere
  numa thread à parte, lendo em blocos até 32 MiB. Um arquivo mudado, um
  link ou uma árvore maior que isso: sem selo.

Uma lista nova assinada sem o módulo (revogação) tira o selo assim que a Loja
a busca (em 10 a 25 minutos, ou com **Atualizar**). Quando a lista vence com o
launcher aberto, os selos somem em até um segundo. Se uma atualização volta atrás,
o digest e o hash da versão anterior voltam juntos.

Regras da release (a última, não pre-release):

- tag `v<version>`, igual ao `version` do manifesto;
- assets: `<id>-<version>.tar.gz`, `module.toml` (cópia avulsa, idêntica byte a
  byte à do pacote) e `preview.png`;
- tarball até 8 MB, até 16 MB descompactado, até 500 entradas, tudo dentro de
  `<id>/`; só arquivos e pastas: link, dispositivo, caminho absoluto ou `..`
  recusam o pacote inteiro. Modos são normalizados (0644; a entrada, 0755).
- o repositório tem o tópico `archr-launcher-module` e é público.

O jeito mais simples de cumprir tudo: o repositório do módulo é a própria
pasta do módulo (`module.toml` na raiz), e o pacote sai da tag com
`git archive`, que já põe tudo dentro de `<id>/` e não leva links nem `.git`;
o `module.toml` avulso da release é o da mesma tag, logo idêntico:

```
git tag v1.0.0
git archive --format=tar.gz --prefix=bateria-detalhada/ \
    -o ../bateria-detalhada-1.0.0.tar.gz v1.0.0
gh release create v1.0.0 --latest ../bateria-detalhada-1.0.0.tar.gz \
    module.toml preview.png
gh repo edit --add-topic archr-launcher-module
```

Gere o pacote fora da pasta do módulo: um `.tar.gz` dentro dela acaba no
próprio pacote. Os dois módulos de exemplo foram publicados assim.

**Confira os assets antes de anunciar.** `gh release create` só sobe o que
está na linha de comando: esquecer o `module.toml` é o erro mais comum (o
Desempenho e chip 0.4.0 saiu assim). A release precisa listar os três:

```
gh release view v1.0.0 --json assets -q '.assets[].name'
# bateria-detalhada-1.0.0.tar.gz
# module.toml
# preview.png
```

Faltou um? Suba na mesma release, sem criar outra tag:
`gh release upload v1.0.0 module.toml preview.png`. O que a Loja mostra
quando algo não bate:

| problema na release | o que a Loja diz |
|---|---|
| sem `module.toml` avulso, ou sem `<id>-<version>.tar.gz` com esse nome exato | "The release does not carry the module package." (`modules.no_package`); sem o `module.toml` o cartão nem mostra nome e versão |
| tag diferente de `v<version>` | "The release tag does not match the module version." (`modules.bad_tag`) |
| `module.toml` avulso diferente do que está no pacote | "The package holds another module.toml than the one shown." (`modules.manifest_mismatch`) |
| asset sem digest no GitHub | "GitHub does not publish the package checksum; it was not installed." (`modules.no_digest`) |
| pacote maior que 8 MB | "The module is larger than the store accepts." (`modules.too_big`) |
| `api_version` ou `min_launcher` acima do launcher | "This module needs a newer launcher." (`modules.incompatible`) |
| sem `preview.png` | nenhum erro, mas a tela de permissões fica sem imagem |

A Loja lê as releases do índice do ArcherOS, refeito a cada 10 minutos: uma
versão nova aparece em 10 a 25 minutos, com o `module.toml` e o selo dela.
**Atualizar (Y)** lê o índice de novo e pergunta outra vez por cada módulo
listado, então mostra a versão assim que ela estiver no índice. Um repositório
fora do índice vem do GitHub e fica guardado por uma hora.
Sem rede, as respostas guardadas continuam valendo.

**Pedir o selo Revisado pelo ArcherOS.** Abra uma issue em
[`archr-linux/archr-modules`](https://github.com/archr-linux/archr-modules)
com o link da release. O mantenedor lê o pacote, confere o digest e publica
uma lista nova (passos acima). O selo vale por pacote: cada versão nova
precisa de revisão nova, e até lá o módulo aparece só em **Todos**, sem selo
e sem atualização automática.

A Loja confere o SHA-256 que o GitHub publica para o asset, exige o
`module.toml` idêntico e valida o pacote antes de colocá-lo em `modules/<id>`.
Um `id` pertence a um repositório: outro repositório com o mesmo `id` é
recusado. A versão anterior fica guardada até a nova funcionar.

**Atualização automática** (Configurações › Sistema › Módulos › "Atualizar
sozinho os revisados", `launcher.modules.autoupdate`, desligada por padrão):
uma vez por dia, 2 min depois do início e nunca durante um jogo, o launcher
instala sozinho a versão nova de um módulo da Loja só se o pacote dela estiver
na lista revisada (pelo digest) e ela não pedir nada novo (permissão, bloco,
atalho, widget, item, página ou passar a ficar aberta); nunca um módulo
desligado ou com falha, nem um pacote que já falhou e voltou atrás, nem sem
uma lista revisada assinada; senão
fica "→ x.y.z disponível". Mesmas checagens da instalação à mão; aviso na
faixa ("X foi atualizado para 1.2.0") e "atualizado sozinho" na lista por uma
semana. Detalhes (Y na lista) mostram o digest do pacote, se ele confere com a
lista revisada, o último uso e as falhas dos últimos 10 min.

### Instalar pelo cartão, sem internet

Desde o launcher 0.27.0. Copie o pacote da release (o `.tar.gz`, sem
descompactar) para `modules/` do cartão de jogos (`/storage/roms/modules`, ou
a do segundo cartão). Ele aparece na Loja de módulos, aba Instalados, como
"No cartão". A página de permissões é a mesma e as conferências também.

- **Selo:** vem do SHA-256 do arquivo na lista revisada assinada. O sistema
  traz uma cópia da lista em `/usr/share/archr-launcher/modules-reviewed.json`;
  entre ela e a guardada da internet, vale a mais nova que a assinatura
  confirma. Só o arquivo da release tem selo, nunca o "Download ZIP".
- **Sem selo:** instala do mesmo jeito, depois da página de permissões, e fica
  com a origem `card`: a Loja nunca o atualiza sozinha.
- **Recusas:** um arquivo sem selo não substitui um módulo da lista revisada, e
  nenhum substitui uma pasta posta à mão.

## 9. API 3 — ajuste de CPU e página de detalhe

A API 3 acrescenta só o que o ajuste automático de CPU
(`examples/modules/ajuste-cpu`) precisa. Nada muda para quem declara
`api_version = 1` ou `2`; num manifesto antigo, as chaves e os tipos abaixo
viram aviso e são ignorados, e `cpu-tune` é erro.

### 9.1 `system = ["cpu-tune"]`

Só o **teto de frequência da CPU** de uma abertura: nunca o governador do
usuário (isso é `cpu-profile`), nunca a GPU nem a memória, nunca escrita
livre em `/sys`. Exige `hooks = ["launch"]` para ter efeito.

- `initialize` traz `cpu: {opps, max_khz}`: as frequências que esta CPU aceita
  agora, em kHz, da menor para a maior (as de boost só com o boost ligado;
  no RK3326, 600000, 816000, 1008000, 1200000, 1296000, 1416000 e, com turbo,
  1512000).
- Em `launch.before`, `{"decision":"modify","changes":{"cpu_max_khz":816000}}`.
  O launcher só aceita um valor de `cpu.opps`; passa `--cpu-max=<kHz>` ao
  `runemu.sh`, que confere o número contra `scaling_available_frequencies`
  (e `scaling_boost_frequencies`) antes de chamar `set_cpu_max_freq`, depois
  do governador. Vale só naquela abertura: ao fim do jogo o `runemu.sh` volta
  ao teto mais alto. Se dois módulos escolhem, vale o primeiro em ordem de
  `id`, como o governador.
- Com algum módulo `cpu-tune` ligado, o launcher passa também `--measure`: o
  `archr-perf-probe` da imagem mede o jogo (qualquer emulador, sem MangoHud)
  e, na volta, o `game.ended` traz, só para módulos `cpu-tune`:

```json
"perf": {"cpu_max_khz": 816000, "seconds": 150, "busy_p95": 71,
         "limit_seconds": 0, "idle_seconds": 3, "current_ma": 420,
         "fastforward_seconds": 0}
```

| campo | significado |
|---|---|
| `cpu_max_khz` | o teto com que o jogo rodou |
| `seconds` | segundos medidos (os primeiros 30 s, carregamento e menus, não contam) |
| `busy_p95` | percentil 95 da ocupação (%) da thread mais ocupada do emulador, a cada segundo |
| `limit_seconds` | segundos em que essa thread passou de 92 % |
| `idle_seconds` | segundos em que ela ficou abaixo de 20 % (pausa, menu, espera) |
| `current_ma` | corrente média da bateria em mA, só descarregando (`null` na tomada) |
| `fastforward_seconds` | segundos de avanço rápido do RetroArch, fora de todos os campos acima (desde o launcher 0.21.2; `0` com uma sonda mais antiga) |

Avanço rápido: o RetroArch da imagem mantém `/run/archr/fastforward`
enquanto ele está ligado, e a sonda deixa fora da medida cada segundo com
esse arquivo e o segundo seguinte (a troca), contando-os só em
`fastforward_seconds`. Os outros emuladores standalone não avisam: o
avanço rápido deles ainda entra na medida como um jogo no limite.

O emulador é o processo mais ocupado **dentro da árvore do lançamento**
(o `runemu.sh` passa o próprio PID à sonda); nada mais do aparelho conta.

É uma **heurística de ocupação da CPU, não uma medida de velocidade**: um
emulador adiantado espera o vsync ou o áudio e um que não acompanha fica
ocupado o tempo todo, mas a sonda não conta quadros. Um módulo não deve
prometer "100 % de velocidade" com ela; a validação contra a contagem de
quadros (`--max-frames`) ainda está pendente. Sessões quase todas ociosas
não dizem nada sobre o ritmo e devem ser descartadas.

Ao fim de cada jogo, mesmo que o `runemu.sh` tenha sido morto, o
`archr-launcher-session` devolve o teto mais alto da CPU.

### 9.2 Linhas e campos novos das páginas

Todos são desenhados pelo launcher; o conteúdo vem de `ui.update` com
`items` para `row:<id>`. O layout continua fixo (o tema muda cores, fontes e
ícones). Cores só por nome (`tone`): `good` (verde), `info` (azul), `bad`
(vermelho), `muted` (cinza) ou nada.

| chave | onde | efeito |
|---|---|---|
| `hint` | página | texto do rodapé, à esquerda dos botões |
| `layout = "detail"` | página | layout de detalhe (abaixo) |
| `open = "<página>"` | linha `list` | A num item envia a ação dele e abre essa página, que mostra só aquele item |
| `alt_action`, `alt_label` | linha `list` | X num item envia `alt_action` com `context.item`; o rodapé mostra `alt_label` |
| `icon` | linha `action` | ícone Lucide do botão numa página de detalhe |
| `aside = [{title, text}, ...]` | página | painel à direita das linhas, até 3 blocos título + texto (`@chave` do locales); a coluna das linhas estreita |
| `aside_note` | página | linha pequena no pé do painel |
| `action`, `action_label` | linha `value` | A envia `action` com `context: {key, value}` (a chave da linha e a escolha mostrada); o rodapé mostra `action_label` |
| `alt_action`, `alt_label` | linha `value` | X, do mesmo jeito; o rodapé mostra `alt_label` |
| `choices = []` | linha `value` | as escolhas vêm do módulo (abaixo); até lá a linha mostra "…" e ◀▶ não fazem nada |
| `type = "page"`, `page = "<id>"` | linha | A abre aquela página do módulo; B volta à anterior |

| `type` | desenho | campos dos itens |
|---|---|---|
| `stats` | até 3 cartões no topo da página, nunca selecionados | `title`, `value` (grande, na cor do `tone`), `subtitle` |
| `header` | cabeçalho da página de detalhe: a capa do jogo, nome, linha e selo | `id` (o do item aberto), `title`, `subtitle`, `badge`, `tone`, `game: {system, game_key}` |
| `bars` | barras com título à esquerda e valor à direita; o `label` da linha é o título da seção | `title`, `value`, `progress` (0–100), `tone` |
| `facts` | linhas nome/valor na coluna da direita | `title`, `value`, `tone` |

**Linhas `value` vivas.** `ui.update` com `target: "row:<key>"` (a `key` da
linha, não um `id`) muda uma linha `value`; cada campo é opcional e só o que
vier muda:

| campo | efeito |
|---|---|
| `choices` | até 32 textos (1–64 bytes cada) no lugar das escolhas do manifesto; uma lista maior ou com algo que não é texto é recusada inteira |
| `labels` | o que a linha mostra para cada escolha, do mesmo tamanho de `choices` (texto, `@chave` ou `{key, args}`); sem ele, as próprias escolhas |
| `value` | a escolha atual: grava o valor da linha **sem** `settings.changed` (o módulo é quem escolheu); precisa ser uma das escolhas (do manifesto ou enviadas) |
| `badge`, `tone` | selo antes do valor, na cor do `tone`; `""` tira |
| `subtitle` | linha de baixo no lugar da declarada; `""` volta à declarada |
| `hidden` | `true` esconde a linha; um `ui.update` sem `hidden: true` mostra de novo |

**Linhas `action`, `page` e `progress` (launcher 0.22.2).** `hidden` também
esconde essas linhas e `subtitle` troca a linha de baixo de uma `action` ou
`page`. O nome em `row:<nome>` é o `action` da linha, o `id` da página que ela
abre ou o `id` da barra.

◀▶ do usuário escolhem entre as escolhas enviadas, gravam e mandam
`settings.changed` com o valor como texto (escolhas enviadas nunca viram
número no arquivo de ajustes). Numa página com `aside`, as linhas `value` têm
44 px, o valor fica à direita e só a linha com o foco mostra ◀ ▶; o selo vem
antes do valor. O `hint` da página continua sendo o texto à esquerda do
rodapé; à direita, A com `action_label`, X com `alt_label` e B Voltar, quando a
linha com o foco os tem.

Exemplo (Desempenho e chip › Tensões e overclock):

```toml
[[settings.pages]]
id = "main"
title = "@title"

[[settings.pages.rows]]
type = "page"
page = "tensoes"
label = "@row.tensoes"
subtitle = "@row.tensoes_sub"

[[settings.pages]]
id = "tensoes"
title = "@title.tensoes"
hint = "@hint.tensoes"              # "X: mesmo undervolt em toda a CPU"
aside = [
    { title = "@aside.boot", text = "@aside.boot_text" },
    { title = "@aside.steps", text = "@aside.steps_text" },
]
aside_note = "@aside.note"

[[settings.pages.rows]]
type = "value"
key = "cpu_1416"
label = "1416 MHz"
subtitle = "@row.default_1350"
section = "@section.cpu"
choices = []
action = "aplicar"
action_label = "@apply"
alt_action = "todos"
alt_label = "@all"
```

```json
{"jsonrpc":"2.0","method":"ui.update","params":{"target":"row:cpu_1416",
 "choices":["1350","1337.5","1325"],"labels":["1350 mV","1337,5 mV","1325 mV"],
 "value":"1325","badge":"novo","tone":"info"}}
```

A na linha manda
`{"method":"action.invoke","params":{"action":"aplicar","context":{"key":"cpu_1416","value":"1325"}}}`.

**Outras páginas.** A primeira página (`main`) é a que abre por
Sistema › Módulos. As outras abrem por uma linha `type = "page"` (B volta),
por um bloco, atalho ou widget do Start com `open = "<id>"`, ou, a de detalhe,
por um item de `list` com `open`. O caminho no topo fica
"Módulos / <título da primeira página> / <título da página>".

Itens de `list` ganham `detail` (segunda linha, à direita), `badge` (selo no
lugar do valor), `tone` e `open: false`: A envia a ação do item sem abrir a
página de `open` (para as páginas seguinte e anterior de uma lista longa).

**Página de detalhe** (`layout = "detail"`): à esquerda o `header`, as `bars`
e as linhas `text` (nota); à direita os `facts` e, embaixo, as linhas
`action` como botões, as únicas selecionáveis. Abre por um item com `open`;
cada botão envia a ação com `context.item` daquele item. Enquanto o módulo
não manda o `header` com o `id` do item aberto, a página fica vazia (nunca
mostra outro jogo). A capa vem da biblioteca do launcher pelo `game` do
`header`; o módulo não lê ROMs nem imagens.

Exemplo completo: `examples/modules/ajuste-cpu`. Desce um degrau só com
folga clara (p95 abaixo de 75 % e menos de 1 % do tempo no limite), sobe um quando
chega ao limite, fica "aprendido" depois de 3 sessões estáveis no mesmo
teto e descarta sessões curtas ou ociosas; N64, PSP, Dreamcast e Saturn
ficam fora. A lista vai em páginas de 18 jogos (os que estão aprendendo, depois
os de fora, depois os aprendidos), com itens `open: false` para a página
seguinte e a anterior, no máximo 20 itens por atualização. Teste no PC: `bash examples/modules/ajuste-cpu.test.sh`.

### 9.3 `system = ["perf-limits"]`

Os **tetos de clock do usuário**, para todos os jogos, e o benchmark de GPU.
Nunca uma tensão, nunca escrita livre em `/sys`: o launcher confere o valor
e chama `archr-perf-limits`, que confere de novo contra as tabelas do kernel
e grava `system.cpu.max_khz` e `system.gpu.max_hz` no `system.cfg`.

- `initialize` traz `cpu: {opps, max_khz}` (como o `cpu-tune`) e
  `gpu: {opps, max_hz}`, em Hz, da menor para a maior.
- O teto vale **em todo jogo** e depois de reiniciar: `set_cpu_max_freq` e
  `set_gpu_min_freq` (`099-freqfunctions`) nunca passam dele, nem o teto de
  uma abertura do `cpu-tune`; a sessão do launcher o devolve depois de cada
  jogo; o boot o aplica (`097-perf-limits`). `0` tira o teto.
- `gpu_bench` roda o `glmark2-es2-wayland` fora da tela, cerca de 10 s, e
  devolve a última linha do script em `result.output` (até 200 bytes, texto
  puro). É a única chamada com resultado; as outras respondem `{}`.
- O módulo não consegue rodar nada disso sozinho: o sandbox não tem root
  nem `/dev/dri`.

Exemplo: o módulo `desempenho` (`archr-linux/archr-module-desempenho`).

### 9.4 `system = ["boot-tuning"]`

As **tensões da CPU e da GPU** e dois passos novos de CPU (1200 e 1296 MHz).
`archr-boot-tuning` grava `/flash/overlays/tuning.dtbo` (nunca o DTB do
sistema, que os updates trocam) e o põe no `FDTOVERLAYS` do `extlinux.conf`.
Tudo em µV, nos passos de 12,5 mV do regulador (RK817). O launcher confere a
forma do valor e o script confere cada passo contra a tabela de fábrica.

**CPU na hora (RK3326, kernel com `px30_cpu_volt`, linux 48).** Os passos de
CPU saem do overlay: todo boot começa nas tensões de fábrica e o script as
move depois que o sistema sobe, e cada mudança vale na hora (`reboot: false`).
Um travamento sob carga cai no watchdog e o boot seguinte já começa nas de
fábrica. A GPU continua no overlay, a partir do próximo boot. Um overlay
antigo com passos de CPU perde esses passos no primeiro boot depois do update.
No RK3562 nada disso existe: lá o undervolt da CPU deixa o clock real mais
baixo (PVTPLL) e `tuning_status` continua `supported: false`.

- `initialize` traz `boot_tuning: {cpu_offset_uv: [-150000, 25000],
  free_uv: -50000, step_uv: 12500}`.
- `tuning_status` devolve a tabela numa linha JSON (até 1200 bytes):
  `{"cpu": [[MHz, escolhido, fábrica, mín, máx], ...], "gpu": [...],
  "pending", "reverted", "supported"}`, tensões em mV (podem ter ,5).
  `escolhido` 0 é a tensão de fábrica, ou passo desligado; `fábrica` 0 é um
  passo novo; `mín` já segue a escada (abaixo). `supported: false` quando o
  aparelho não tem tabela. Com a CPU na hora vêm também `runtime: true`,
  `offset` (o deslocamento comum de todos os passos, ou `null`), `free`
  (-50), `passed` (o degrau mais fundo aprovado, 0 sem nenhum), `next` (o
  próximo degrau que pode ser testado, ou `null`), `trial` (`{offset, boots,
  min, prev}`: boots e minutos que faltam e o deslocamento a que um
  travamento volta, `null` se os passos eram diferentes; ou `null`), `test` (`{state: "running"
  | "passed" | "failed" | "stopped", offset, left, reason}` do último teste,
  ou `null`) e `busy` (`"cpu"` com um teste ou período de teste da CPU,
  `"ddr"` com a RAM em teste, ou `null`).
- `tuning_set` com `{table: "cpu" | "gpu", mhz, uv}` grava um passo; `uv` 0
  volta à tensão de fábrica, ou desliga um passo novo.
- `cpu_offset` (µV) põe todos os passos de CPU à mesma distância da tensão de
  fábrica; um passo novo ligado parte da tensão de fábrica do passo acima.
- `uv_test` (µV, de -12500 a -150000) começa o teste de um degrau, cerca de
  10 min, em segundo plano, e responde logo `{"ok": true, "started": true,
  "offset", "seconds"}`; o módulo acompanha por `tuning_status`.
- `tuning_reset` volta tudo ao de fábrica (o que a escada aprendeu fica).
- As escritas respondem a linha do script: `{"ok": true, "reboot": true |
  false}` ou `{"ok": false, "error": ...}`, com `out_of_range`, `no_step`,
  `no_stock`, e com a CPU na hora `locked` (degrau ainda não aprovado),
  `trial` (mais fundo que o período de teste em curso), `testing`,
  `ddr_busy` (a RAM está em teste), `no_runtime`, `kernel`. O launcher não
  reinicia.
- **A escada (CPU na hora).** De 0 a -50 mV, livre. De -62,5 a -100 mV
  ("avançado") e de -112,5 a -150 mV ("extremo"), um degrau por vez: -62,5
  pode ser testado logo; cada degrau abaixo só depois que o de cima passou no
  teste. O teste: os 4 núcleos no passo mais alto com contas conferidas
  (SHA-256, zlib, inteiros grandes: o mesmo resultado em toda volta) por 70%
  do tempo, depois os outros passos, um memtester de 64 MB junto, e para
  (sem reprovar) acima de 90 °C. Passou: o valor salvo é o degrau + 12,5 mV,
  em período de teste por 5 boots limpos ou 3 h; um boot sujo nesse período
  volta na hora ao de antes, com aviso. Fora do período de teste, dois boots
  sujos seguidos voltam às de fábrica. Uma mudança por vez: nada na CPU
  enquanto a RAM está em teste, e o contrário.
- Faixas do script: CPU de 50 mV abaixo (até 150 pela escada) a 25 mV acima
  da tensão de fábrica, nunca abaixo de 850 mV; passos novos entre as tensões
  de fábrica dos passos vizinhos; GPU só entre 1,1 V, o piso do vdd_logic
  que também alimenta a RAM (abaixo disso a memória se corrompe), e a tensão
  de fábrica, que é o teto do regulador.
- **A volta é automática.** Com um ajuste no overlay, o initramfs arma o
  watchdog (30 s) e conta os boots em `/flash/tuning.trial`; o desligamento
  normal zera a conta. Dois boots seguidos sem desligar direito (um
  travamento, o watchdog reiniciando) e o terceiro põe de volta o overlay
  neutro e avisa o jogador. Testado no R36S a -50 mV: dois travamentos e as
  tensões de fábrica de volta em menos de 2 minutos, sem tocar no console.
  Com a CPU na hora a conta é do próprio script (`/storage/.config/archr-tuning`).

### 9.5 `system = ["ddr-speed"]`

A **velocidade da RAM**, na hora, sem reiniciar (launcher 0.22.0). No RK3326
o `px30_dmc` sobe com a RAM a 528 MHz e `archr-ddr-speed` leva ao valor do
usuário (`system.ddr.mhz`) assim que o sistema sobe. No RK3562 quem treina a
RAM é o loader no eMMC: só a leitura existe e toda mudança é recusada.

- `initialize` traz `ddr_speed: {mhz: [0, 450, 528, 666, 786]}` (0 é o
  padrão).
- `ddr_status` devolve uma linha JSON (até 600 bytes): `{"supported", "mhz"
  (a velocidade agora), "target", "setting" ("auto" ou MHz), "levels" (as da
  placa), "default" (666), "ddr_type", "tested" (786 aprovado), "pending"
  (velocidade nova ainda não confirmada), "busy" ("cpu" | "ddr" | null),
  "test" ({state: "running" | "passed" | "failed", mhz, mb, reason} ou
  null)}`. No RK3562: `{"supported": false, "mhz": 920}`.
- `ddr_set` com 0, 450, 528, 666 ou 786 grava e aplica na hora:
  `{"ok": true, "mhz"}` ou `{"ok": false, "error": "not_offered" |
  "needs_test" | "testing" | "cpu_busy" | "switch" | "unsupported"}`.
- `ddr_test` começa o teste de 786 MHz em segundo plano (memtester de até
  300 MB com a RAM trocando 666↔786 a cada meio segundo, depois 64 MB a 786)
  e responde `{"ok": true, "started": true, "mhz": 786, "mb"}`; aprovado,
  786 fica salvo e em uso.
- As velocidades: 450 "Economia", 528 "Seguro", 666 "Padrão" e 786
  "Experimental". O 786 só existe nas placas cuja árvore de fábrica o usa (R36S
  original e Soy Sauce, não os clones), com RAM LPDDR3/LPDDR4 (o DDR3-1333
  não aguenta, e o loader só diz o tipo), e só depois do teste. Nenhuma pede
  tensão nova: o vdd_logic já fica em 1,1 V pela GPU.
- **A volta é automática.** Uma troca que o kernel não faz, ou dois boots
  seguidos que acabam antes dos 180 s de confirmação (um travamento logo
  depois de uma mudança conta como o segundo), descem um nível (786 → 666 →
  528) e avisam o jogador.

### 9.6 `system = ["refresh-rate"]`

A **taxa de atualização da tela** do sistema, a mesma de Som e tela › Taxa de
atualização (launcher 0.24.0). O módulo sugere uma taxa e o usuário decide.

- `refresh_status` devolve uma linha: a taxa em uso, a própria da tela e todas
  as que ela lista, separadas por vírgula, em Hz. Exemplo num clone do R36S:
  `58.5 58.5 58.5,120,90,75.47,60.099,60,59.94,59.728,57.5,50`. Uma taxa só
  quer dizer que não há o que escolher (RG43V PRO).
- `refresh_rate` recebe uma dessas taxas, escrita igual. O launcher confere,
  troca e pergunta "Manter?": sem resposta em 10 s a tela volta à taxa de
  antes, mesmo que o launcher feche nesse meio-tempo. A resposta `{}` diz só
  que a pergunta foi feita; leia `refresh_status` para saber qual ficou.
- Só funciona com uma página das Configurações aberta (a do módulo, por
  exemplo): sem ela ninguém veria a pergunta.
- Uma taxa que a tela não lista responde `-32000`.
- O módulo não escolhe a taxa de um jogo. Essa é do usuário, no menu do jogo.

## 10. API 4 — apps

Um módulo com a API 4 pode ter **um app**: um item próprio no carrossel que
abre telas inteiras do módulo (catálogo, detalhe, busca, avisos) e que pode
instalar jogos e ports na biblioteca. Como no resto, o módulo **descreve** e o
launcher **desenha**: as telas usam os layouts do tema (`games` e
`details_*`), a paleta e o tamanho de texto do usuário, em 640×480, 720×720 e
480×320. A proposta completa está em
`docs/superpowers/specs/2026-11-09-modulos-apps.md`. Exemplo funcionando:
`examples/modules/catalogo-demo` (sh + jq, catálogo local, sem rede); teste no
PC: `sh examples/modules/catalogo-demo.test.sh`.

Enquanto um app está aberto, a música de fundo do tema (`music`, desde o
launcher 0.6.2) fica parada; ela volta quando o app fecha.

### 10.1 Manifesto

```toml
api_version = 4
[run]
mode = "daemon"            # obrigatório para apps

[app]
label = "@app.name"        # nome no carrossel; padrão: o nome do módulo
subtitle = "@app.subtitle" # linha no painel enquanto não há resumo
icon = "store"             # Lucide; padrão: o ícone do módulo
art = "art/app.png"        # opcional: PNG, JPEG ou WebP do pacote, até 1 MiB
home = "catalog"           # id da primeira tela

[permissions]
install = ["gb", "gbc", "ports"]
launch = true              # "Jogar" depois de instalar
```

- Um `[app]` por módulo. Com `mode = "oneshot"` ou sem `home` o módulo não
  roda; num manifesto com `api_version` menor que 4, `[app]` vira aviso e é
  ignorado, e `install` é erro. O `--check-module` confere o ícone e a arte.
- `install` lista pastas de sistema (`gb`, `pico-8`) e `"ports"` (PortMaster);
  o sistema só é conferido contra o catálogo de sistemas na hora de instalar.
  A Loja mostra "Tem telas próprias" e "Instala jogos em: <nomes dos
  sistemas>" (âmbar) antes de instalar.
- **Carrossel:** a linha `@app:<id>` entra depois das coleções e se move, se
  esconde e guarda a ordem como um sistema (Y › Mover, Ocultar). Arte:
  `systems/app-<id>.png` do usuário ou do tema, depois a `art` do módulo,
  depois o ícone grande. O resumo à direita e no painel vem de `ui.update`
  para `app:summary` (`value`).

### 10.2 Execução

- A no item abre o app **na hora**: o nome dele no cabeçalho, o indicador de
  espera na lista vazia e só B (sai do app) até chegar a primeira
  `screen.show`; sem nenhuma em 30 s, o launcher diz que o app não está
  respondendo, e B sai. O mesmo A inicia o **processo do app**: o mesmo sandbox, com
  `ARCHR_MODULE_ROLE=app` (`daemon` nos outros), `MemoryMax=96M`,
  `TasksMax=32`, fora do limite de 3 daemons; um app aberto por vez. O
  `initialize` traz `role: "app"`; depois do `{"ready": true}` o launcher manda
  `screen.opened {screen: "<home>"}`. O módulo pode também mostrar a primeira
  tela logo depois do `initialize`.
- Um módulo só com `[app]` (e páginas em Configurações) **não tem daemon
  permanente**: roda só com o app aberto. Com blocos, atalhos, widgets, itens
  do Y ou eventos, são dois processos: o de sempre e o do app. Os dois
  recebem `settings.changed`; uma ação das páginas vai ao daemon, ou ao app
  quando só ele roda.
- O app termina (`shutdown`, 500 ms, depois é morto) com B na primeira tela,
  ao abrir um jogo, ao desligar ou reiniciar pelo launcher e ao fechar o
  launcher. Suspender o aparelho não fecha o app: ele para junto com o
  sistema e, ao acordar, está onde estava. Uma conexão que estava aberta
  costuma cair na suspensão (o Wi-Fi volta em alguns segundos), então o app
  deve tentar de novo o que estava baixando. Nunca é reiniciado sozinho; se morre, a tela fecha com "X parou"
  e uma saída com erro conta como falha (seção 3).
- START, em qualquer tela do app, abre as páginas do módulo em Configurações
  (se ele tem); ao sair delas, o app continua onde estava.

### 10.3 Telas (módulo → launcher, notificações)

| método | params |
|---|---|
| `screen.show` | `{id, title, layout: "collection" \| "detail", ...}` (abaixo) |
| `screen.patch` | `{screen?, append?, more?, chips?, footer?, target?, ...}` (abaixo) |
| `screen.toast` | `{text, tone?}`: a faixa de aviso do launcher, sem o limite de 10 s do `ui.notify` |
| `screen.confirm` | `{id, text, yes?, no?}`: a pergunta do launcher, com "não" no foco; resposta `screen.answer` (para remover jogos e ports, o launcher pergunta ele mesmo: 10.5) |
| `screen.busy` | `{text}`: indicador de espera até a próxima `show` ou `patch`; `{text: null}` tira |
| `screen.offline` | `{text?}`: selo "Sem conexão" (ou o texto) na faixa dos chips; `{text: null}` tira |
| `screen.qr` | `{id, title?, value, text?, code?}`: código QR sobre a tela, para abrir uma página ou aprovar uma entrada no celular (abaixo); `{id, value: null}` tira |

**Coleção** (`layout = "collection"`), desenhada com o layout `games` da
visualização ativa: `chips` (até 8, `{id, label, selected}`), `items` (até 50
por mensagem e 1000 por tela, `{id, title, subtitle?, badge?, tone?,
image?}`), `more` (há mais), `buttons: {x?: {label, action}, y?: {...}}` e
`footer` (texto à esquerda dos botões no rodapé). O `subtitle` do item vai na
linha de informação sob a capa e o `badge` é um selo à direita da linha, na cor
do `tone` (`good`, `info`, `bad`, `muted`).

**Detalhe** (`layout = "detail"`), desenhado com os retângulos `details_*`:
`image`, `gallery` (até 8), `subtitle`, `facts` (até 8, `{title, value,
tone?}`), `text` (até 4000 caracteres, com quebras de linha; rola com ↑↓) e
`buttons` (até 4, `{id, label, icon?, action, progress?, hint?, disabled?}`;
`progress` 0–100 preenche o botão e entra no rótulo, "Baixando 58%"; `hint` é
o que a dica do A diz nele, quando não é o rótulo, "Cancelar download";
`disabled: true` desenha o botão apagado e o A não faz nada nele, para ele
ficar no lugar durante uma espera) e `transfer` (abaixo).

Os botões ficam sempre numa linha: o launcher diminui o texto, tira os ícones
antes de cortar uma palavra e, se ainda faltar espaço, corta o rótulo com "…";
um rótulo nunca quebra em duas linhas. Rótulos curtos ("Apagar", "Página")
cabem inteiros com três botões em qualquer tela.

**Espera no detalhe** (`transfer`, launcher 0.5.0 com `screen.transfer` em
`capabilities`): `{steps, step, done?, total?}`, `steps` até 4 textos
(texto ou `{key, args}`), `step` o que está rodando (0 é o primeiro), `done` e
`total` em bytes (`total` 0: desconhecido). O launcher desenha as etapas
numeradas acima dos botões e, embaixo, "15,7 de 27,0 MB · 1,8 MB/s" e "faltam
~6 s", com a velocidade medida por ele entre as mensagens; o texto da tela
cede o espaço. Mande o `transfer` inteiro a cada mudança (no `screen.show` ou
num `screen.patch` com `transfer`); outro `step`, menos bytes ou outro `total`
recomeçam a medida; `transfer: null` tira a espera. Uma espera típica
(maquete Progresso-itch-baixando): `step` 0 "Baixar" com os bytes, `step` 1
"Instalar em Mega Drive" enquanto o `rom.install` roda; o primeiro botão com
`progress`, `action` que cancela e `hint: "Cancelar download"`, os outros
`disabled` no mesmo lugar.

Um `screen.show` com o id de uma tela que já está na pilha a **substitui no
lugar**, mantendo a posição do usuário e as telas acima dela (para atualizar
depois de mudar um ajuste); um id novo vai para o topo (até 8 telas; além
disso, a nova toma o lugar do topo).

`screen.patch` muda a tela `screen` (o id; sem ele, a do topo): `append`
acrescenta itens, `more` e `footer` trocam, `chips` substitui os chips, e
`target` muda uma parte: `"item:<id>"` com `title`/`label`, `subtitle`,
`badge`, `tone`, `image`; `"button:<id>"` com `label`, `action`,
`progress` (`null` tira a barra), `hint` e `disabled`. `transfer` (sem
`target`) troca a espera do detalhe; `null` a tira. Patches e shows chegam à tela no máximo 4
vezes por segundo (juntos com os `ui.update`); mais de 256 esperando são
descartados com aviso no log. Um patch só refaz os itens que mudou ou
acrescentou; de vários `screen.toast` juntos, só o último aparece.

Ids de telas, itens, chips e botões e nomes de ações têm de 1 a 128
caracteres, sem caracteres de controle; um item sem id válido fica de fora.
Campos que o launcher não conhece (num botão, num item) são ignorados. Os
chips que não cabem rolam com L/R, sempre com o escolhido à vista, e setas
nas pontas dizem que há mais.

**Imagens** (`image`, `gallery`): só arquivos dentro do `HOME` do módulo
(`module-data/<id>`), por caminho relativo. O launcher abre o caminho uma
pasta por vez sem seguir nenhum link (`openat` com `O_NOFOLLOW`): recusa `..`,
caminho absoluto, qualquer link simbólico no caminho, arquivo com outro nome
(link físico), arquivo acima de 4 MiB e formato que não seja PNG, JPEG ou WebP
(pelos primeiros bytes); a imagem recusada some e a tela segue. Só as imagens
que a tela mostra agora (o item escolhido e os vizinhos, a imagem do detalhe)
são lidas, como as capas de uma lista de jogos. Os bytes lidos dessa abertura
vão para uma cópia do launcher (`module-data/.pictures/<id>`, fora do alcance
do módulo, apagada a cada abertura do app; até 256 cópias e 64 MiB, saindo as
usadas há mais tempo, nunca uma que a tela mostra), e é essa cópia que ele
decodifica e reduz ao tamanho de uso fora da thread de desenho, num cache
próprio (`thumbs/apps`): trocar o arquivo depois da checagem não muda o que
aparece. **Ícones**: nome Lucide, com o SVG intacto em `icons/` do módulo
(conferido na hora).

Um item pode chegar sem `image` e ganhá-la depois com
`screen.patch {screen, target: "item:<id>", image}`; até lá, a tela mostra o
quadro vazio. Com `screen.visible` (10.4) o app baixa só as capas da janela
que a tela mostra.

**Código QR** (`screen.qr`): o launcher desenha o código em preto sobre um
quadrado branco (o que a câmera do celular lê, qualquer que seja o tema), com
`title` em cima e `text` (até 3 linhas) e o endereço embaixo. `value` é uma
página `https://` de até 512 bytes, sem espaços nem caracteres de controle;
outro valor é recusado com aviso no log. `code` (até 16 caracteres) aparece
em letra grande entre o código e o texto: o código que o celular mostra numa
entrada por QR, para o usuário conferir. Um `screen.qr` novo troca o que está
aberto (o mesmo `id` atualiza o texto); fica sobre a tela até B ou A, que o
fecham e mandam `screen.dismissed {id}`; as outras teclas não fazem nada. Uma
`screen.confirm` aberta por cima é respondida antes.

**Textos:** `@chave` e `{key, args}` como no resto; outro texto (nome e
descrição de um jogo vindos da rede) é texto puro: nada de HTML ou formatação.

### 10.4 O que o app ouve (launcher → app)

Notificações (sem `id`), com o nome do evento como método:

| método | params | quando |
|---|---|---|
| `screen.opened` | `{screen}` | o app abriu; `screen` é o `home` |
| `screen.select` | `{screen, item}` | A num item |
| `screen.chip` | `{screen, chip}` | L/R trocaram o chip escolhido |
| `screen.more` | `{screen, count}` | o cursor chegou a 5 itens do fim de uma lista com `more`; uma vez até o próximo `append` |
| `screen.search` | `{screen, text}` | SELECT abriu o teclado do launcher (até 64 bytes) e o usuário confirmou |
| `screen.answer` | `{id, yes}` | a resposta de um `screen.confirm` (B é "não") |
| `screen.back` | `{screen}` | B fechou essa tela; a de baixo volta |
| `screen.dismissed` | `{id}` | B ou A fechou o `screen.qr` com esse id |
| `screen.visible` | `{screen, from, to}` | os itens que a coleção desenha (índices a partir de 0, inclusive), ao abrir e quando a janela muda (rolagem, chip, `append`), depois de 150 ms parada; num detalhe, `from = to` = a imagem mostrada (0 é `image`, depois a galeria) |
| `port.progress` | `{name, progress}` | o script do PortMaster disse quanto falta |

Os botões do módulo chegam como `action.invoke` (pedido, como hoje), com
`context: {screen, item?}` para X e Y de uma coleção (`item` é o item
escolhido) e `context: {screen, button}` para um botão do detalhe. Na coleção:
↑↓ movem, L/R trocam o chip (sem chips, pulam uma página), A escolhe, X/Y são
do módulo, SELECT busca, START abre os ajustes, B volta. No detalhe: ↑↓ rolam
o texto, L/R passam pelos botões (como no detalhe de um jogo), A aperta o
botão, X passa para a próxima imagem da galeria, START, B volta. B na primeira
tela sai do app.

### 10.5 Instalar jogos e ports (pedidos, só do processo do app)

| método | params | result |
|---|---|---|
| `rom.install` | `{system, file, name?, cover?, meta?: {developer, description, year}, replace?}` | `{game_key}` |
| `rom.list` | `{}` | `{games: [{game_key, system, size, date}], used, limit}` (bytes; os ports contam) |
| `rom.remove` | `{game_key}` | `{removed: true \| false}` |
| `port.install` | `{name}` | `{game_key}` (o script de início do port, para "Jogar") |
| `port.list` | `{}` | `{ports: [{name, game_key, date}]}`, só os que o módulo instalou |
| `port.remove` | `{name}` | `{removed: true \| false}` |

**Só depois de uma ação do usuário:** cada A, X ou Y numa tela do app
(`action.invoke`) libera **um** `rom.install` ou `port.install` nos 5 s
seguintes; sem isso, `-32001`. Por isso o app baixa primeiro e instala com um
botão próprio ("Instalar"). A licença vale para uma instalação, não para um
item: o launcher não sabe qual item o botão do módulo representa (aceito).

`rom.install`: o sistema precisa estar em `install`, no catálogo de sistemas,
ser uma pasta dentro de `/storage/roms` e ser **emulado**: lançado por
`/usr/bin/runemu.sh` (não `%RUNCOMMAND%` nem `/bin/sh %ROM%`), fora dos ramos
de shell do `runemu.sh` (`ports`, `windows`, `setup`, `shell`) e sem nenhuma
extensão que o próprio aparelho executa (`.sh`, `.bash`, `.run`, `.appimage`,
`.desktop`, `.py`, `.pl`, `.jar`): o que fica nessas pastas roda como root.
`.exe`, `.bat` e `.com` de um sistema emulado (DOS) rodam dentro do emulador e
valem. `tools`, `windows`, `setup`, `shell`, `moonlight`, `music`, `idtech`,
`scummvm` e `j2me` são recusados já no manifesto. `file` (dentro do `HOME`,
mesmas regras das imagens) tem uma extensão do sistema que não seja das de
cima (`.zip` só se o sistema aceita), até 64 MiB. O arquivo é aberto uma
vez, na checagem, e a cópia lê essa abertura (no máximo o tamanho que ele
tinha, senão falha): o módulo não troca o que é copiado depois de conferido.
Uma `cover` que não seja imagem válida fica de fora; o jogo entra. O launcher
dá um nome seguro a partir de `name` (sem `/`, `..`, caracteres de controle;
colisão ganha ` (2)`), grava o arquivo inteiro com outro nome e só então o
põe no lugar, sem nunca sobrescrever um arquivo que já esteja lá, na primeira
pasta do sistema (onde uma cópia pela rede também cai); a capa vai para
`media/images/` e `name`, `desc`, `developer` e `releasedate` vão para o
`gamelist.xml` (o mesmo editor do raspador); o sistema é lido de novo e o jogo
aparece na hora. No máximo uma cópia por vez, um `rom.install` por segundo por
módulo e 2 GiB por módulo, jogos e ports juntos (`-32003`, "quota exceeded");
o que está errado no pedido é recusado antes (`-32602`, `-32001`) e não conta.

**Nova versão de um jogo** (`replace: <game_key>`; o launcher que aceita lista `rom.install.replace` em `capabilities`, e um app só deve usar com ele: um launcher anterior ignora o campo e instalaria uma segunda cópia): troca um jogo que o
próprio módulo instalou pelo arquivo novo, **no mesmo caminho e com o mesmo
nome** (o `name` do pedido é ignorado), para que os saves e estados, que têm o
nome da ROM, continuem valendo. O jogo precisa estar no registro do módulo,
ser do mesmo sistema e do mesmo tipo de arquivo (extensão) e estar como foi
instalado (tamanho e data): um arquivo que o usuário mudou é dele e o pedido é
recusado (`-32001`), antes e de novo logo antes da troca. O arquivo novo é
gravado inteiro com outro nome na mesma pasta e posto no lugar do antigo de
uma vez (`rename`); sem `cover`, a capa antiga fica. O registro troca a
entrada (não soma outra) e a cota desconta o tamanho antigo. O app pode
oferecer "Atualizar" quando a página do jogo mostra outro arquivo que o que
ele guardou ao instalar.
A cópia acontece fora da thread do módulo: a resposta vem quando termina.

**Remover:** o módulo só manda `rom.remove` ou `port.remove`, para algo que
**ele mesmo instalou** (`-32001` senão; uma ROM que mudou de tamanho ou data
desde a instalação também é recusada). O launcher mostra **a pergunta dele**
("Remover <nome>?", com Cancelar no foco, nos textos do launcher, uma por vez;
um `screen.confirm` do módulo nunca a esconde: espera ela ser respondida) e só
age com o "sim"; a resposta vem depois: `{removed: true}` ou
`{removed: false}`. O módulo não ouve essa pergunta. `rom.remove` apaga a ROM,
a capa e a entrada do `gamelist.xml`.

`port.install` (com `"ports"` em `install`): `name` é o nome de um arquivo do
catálogo do PortMaster, `^[a-z0-9][a-z0-9._-]*\.zip$` (até 64). Um port que
já está instalado e não é do módulo é recusado com `-32005` ("port already
installed"): pelo `port.json` antes de rodar o script, e pelo próprio script
(saída 3, quando algum arquivo do port já existe em `ports/`); fora do
catálogo do PortMaster (saída 4), `-32004` ("not found"); outra falha,
`-32000` com a última linha de erro do script. O launcher **nunca** recebe arquivos do módulo para ports (os
scripts deles rodam como root): ele roda o script do sistema
`/usr/bin/archr-port-install install <name>` (`uninstall` para
`port.remove`), que usa o próprio PortMaster para baixar do lançamento
oficial, conferir o md5 e extrair. Um por vez, até 15 min; linhas
`PROGRESS <0-100>` na saída do script viram `port.progress` para o app; o erro
(`-32000`) traz a última linha de erro do script. Parado (tempo esgotado, um
jogo começando), o script recebe `SIGTERM` para desfazer o que começou e, 15 s
depois, `SIGKILL`. O port passa a ser do módulo só quando o `port.json` que o
PortMaster deixa com esse `name` aponta um script de início (`items`); o
tamanho dos arquivos dele conta na cota; como esse tamanho só é conhecido
depois da instalação, um port pode passar da cota uma vez (aceito), e o
próximo pedido já é recusado. `game.launch` funciona para esse
script (`system: "ports"`, o `game_key` da resposta); outros ports e
ferramentas continuam fora.

O que cada módulo instalou fica em `module-data/installed.toml`, fora do
alcance dele (o módulo só vê `module-data/<id>`), com tamanho e data de cada
ROM; ao remover o módulo, os registros dele saem (o que ele instalou fica do
usuário). `rom.list` e `port.list` devolvem só o que ainda existe. O módulo
nunca lê a pasta de ROMs nem a biblioteca.

**Limites do processo do app:** até 256 linhas esperando o launcher (mais é
quebra de protocolo e o processo para); as cópias das imagens, como em 10.3
(uma imagem já vista, pelo mesmo arquivo, não é lida de novo). O `initialize` lista em `capabilities` os métodos `screen.*` que o
launcher desenha; um método que não está lá (um launcher antigo sem
`screen.qr`, por exemplo) é recusado com aviso no log, e o app deve seguir sem
ele. Desde o launcher 0.5.0 a lista traz também `screen.transfer` (a espera no
detalhe), `button.hint` e `button.disabled`: um launcher anterior ignora esses
campos, então o app só deve contar com eles (mudar os botões durante uma
espera, por exemplo) quando estão na lista.

## 11. API 5 — apps do sistema

Um **app do sistema** é um programa que o próprio sistema traz (hoje, só o
**Arquivos**, veja `docs/arquivos.md`). O código dele vem no pacote
`arch-player`, junto com a imagem e as atualizações do sistema; o módulo da
Loja com o mesmo id **não tem código nenhum**: só liga e desliga o app e mostra
a lista de permissões. Por isso a API 5 existe: sem ela, um app que mexe nos
arquivos do usuário teria de ser um processo de módulo, isolado demais para
isso, ou ficar fora da Loja e do menu de módulos, sem como ser desligado.

### 11.1 O manifesto

```toml
id = "arquivos"
name = "Arquivos"
version = "1.0.0"
api_version = 5

[run]
runtime = "system"
entry = "arquivos"          # igual ao id; é a chave da lista fixa abaixo

[app]
label = "Arquivos"
subtitle = "Gerenciador de arquivos"
icon = "icons/folder-open.svg"

[permissions]
files = true
```

Regras (o launcher recusa o pacote se alguma falhar):

- `runtime = "system"` exige `api_version = 5`. Não há `run.mode` nem
  `run.entry` de arquivo: nada roda.
- `entry` precisa ser um app da **lista fixa compilada no launcher** e igual ao
  `id`. Hoje a lista tem uma linha: `arquivos` → `/usr/bin/start_archfiles.sh`.
  Um módulo comum não pode usar um id reservado dessa lista.
- `[app]` é obrigatório (`label`, `subtitle`, `icon`; sem `home` nem `art`).
- `permissions.files = true` é obrigatório, e nenhuma outra permissão é aceita.
  `files` só vale com `runtime = "system"`. A linha da permissão sai em **âmbar**,
  a primeira da lista.
- `hooks`, `start`, `quick`, `settings` e `limits` são recusados.
- `--check-module` aceita um pacote sem código.

### 11.2 O launcher nunca roda um processo

O launcher **nunca** inicia um processo para um app do sistema: não há daemon,
nem oneshot, nem sandbox, nem `initialize`. O item do carrossel entrega a tela
ao script de início, do mesmo jeito que entrega a um jogo
(`game '/usr/bin/start_archfiles.sh'`). Se o script não existe (sistema mais
velho que o app), o launcher mostra o aviso "Precisa de uma atualização do
sistema" e fica onde está. O item só aparece com o script presente, a não ser
que o módulo da Loja esteja instalado (aí a linha aparece e o aviso explica).

### 11.3 Ligado por padrão e o marcador

- **O app vem ligado.** Sem registro do módulo, o app está ligado: o jogador
  não precisa instalar nada.
- **A Loja liga e desliga.** Instalar o módulo "Arquivos" da Loja é só o botão
  do app; o módulo instalado manda (a chave e o consentimento dele, como em
  qualquer módulo). Remover o módulo da Loja desliga o app e deixa o script do
  sistema intacto; instalar de novo liga.
- **O marcador** `/storage/.config/archr-launcher/system-apps` lista, um id por
  linha, os apps do sistema ligados. O launcher **sempre** o escreve (a cada
  `reload`, só quando o conteúdo muda), para o lado do sistema, o `arch-player`,
  saber se o Arquivos está ligado:
  - arquivo **ausente** = o padrão, **ligado**;
  - arquivo com `arquivos` = ligado;
  - arquivo **vazio** (e não removido) = **tudo desligado**.
- No player, `arquivos::installed` pede o script `/usr/bin/start_archfiles.sh`
  **e** (marcador ausente **ou** com a linha `arquivos`).

### 11.4 `ARCHR_API_VERSION`

A variável `ARCHR_API_VERSION` que o launcher passa a um módulo é a **API do
launcher** (hoje 6), não a do módulo; os módulos de API 1 a 4 continuam rodando
sem mudança. Um launcher mais velho recusa um `api_version = 5` ("API mais nova
que a do launcher"), então um módulo de app do sistema não instala em
launchers anteriores à 0.20.0.

## 12. API 6 — pasta própria nas ROMs (`roms_folder`)

Para arquivos que o usuário troca com o PC (exportar e importar um perfil, por
exemplo), um módulo pede uma pasta própria dentro das ROMs:

```toml
api_version = 6
min_launcher = "0.21.22"

[permissions]
roms_folder = true
```

- A pasta é `/storage/roms/<id>/` (`ARCHR_MODULE_ROMS`). O launcher a cria
  antes de o módulo rodar, com o dono sendo o usuário do módulo e modo 0755:
  o PC a vê pelas pastas de rede (Samba, HTTP) e grava nela como o sistema.
- Só ela é gravável. Sem `read = ["roms"]` o módulo não vê o resto das ROMs;
  com ele, o resto continua só leitura (`BindReadOnlyPaths=/storage/roms`, e a
  pasta própria por cima com `BindPaths`). `backup` e `backups` continuam
  inacessíveis.
- Um `id` que é nome de pasta de um sistema do catálogo (`gb`, `snes`…), de um
  apelido (`bios`, `screenshots`) ou de `backup`/`backups` nunca ganha a
  pasta; nem uma pasta que já existe e não é do módulo. Nesses casos o módulo
  não roda (o log do launcher diz por quê).
- Remover o módulo **não apaga** a pasta: ela é do usuário.
- Na Loja, a permissão aparece como "Tem uma pasta própria nas ROMs, que o PC
  também vê", em âmbar se o módulo também tem `net`.

Exemplo, num oneshot `sh`:

```sh
#!/bin/sh
# Exporta o perfil para o PC buscar em \\<console>\roms\ajuste-cpu\
cp "$ARCHR_MODULE_DATA/perfil.json" "$ARCHR_MODULE_ROMS/perfil.json"
```
