# Arquivos

O **Arquivos** é o gerenciador de arquivos de dois painéis do ArcherOS, feito
para o controle do console: copiar, recortar, colar, renomear, apagar com
lixeira, permissões, busca, um editor de texto e a execução de scripts, sem
teclado nem mouse. Ele vive no `arch-player` (telas **S40a–S40q**, em
`crates/archr-player/src/arquivos/`) e usa o motor de arquivos do player
(`crates/archr-player/src/files/`). As maquetes aprovadas estão em
`docs/arquivos/maquetes/`.

## O que o sistema garante

- **Vem com o sistema.** O código está no pacote `arch-player`, junto da imagem
  e das atualizações. O módulo "Arquivos" da Loja não tem código: só liga e
  desliga o app (`docs/modulos.md`, seção 11, API 5).
- **Vem ligado por padrão.** Sem nenhum registro, o Arquivos está ligado.
  Para o player, `arquivos::installed` é verdadeiro quando o script
  `/usr/bin/start_archfiles.sh` existe **e** o marcador
  `/storage/.config/archr-launcher/system-apps` está ausente ou lista
  `arquivos`. O launcher sempre escreve o marcador; um arquivo **vazio** (não
  removido) quer dizer "tudo desligado".
- **Funciona em 480×320.** Toda tela S40 é capturada em 480×320, 640×480,
  720×720 e 1024×768, sem texto cortado nem fora da tela.
- **Cores e vidro vêm do tema** (tema padrão: Ellegance). Só os ladrilhos de
  tipo de arquivo, os mesmos do S16, têm cor fixa.
- **A thread de desenho nunca toca o disco.** Listagens, tamanhos de pasta,
  cópias, hashes, buscas e execuções rodam em trabalhadores (`net::Jobs` e
  jobs do motor). Nada ficou mais lento que o S16 (abertura e velocidade de
  cópia).
- **Nomes são `OsStr`.** Toda operação trabalha com o nome real do arquivo,
  nunca com o texto mostrado.

## Como o player escolhe S40a ou S16a

O cartão **Arquivos** do início chama `home::files_target`: se o Arquivos está
instalado (regra acima), abre o **S40a**; senão abre o **S16a**, o gerenciador
antigo do player, que continua como alternativa (por exemplo, num sistema mais
velho sem o script). A conta roda quando o jogador aperta A, nunca no desenho.

O script `/usr/bin/start_archfiles.sh` roda o player sozinho:
`archr-player --arquivos [--dir PASTA]`, sem splash, sem novidades e sem o
início; B na tela Locais sai do app. O launcher, ao abrir o item do carrossel,
entrega a tela a esse script como faz com um jogo. Executar um script em tela
cheia sai com o código 43 e o `start_archplayer.sh` roda o pedido
(`/usr/lib/archr/run-request.sh`), como no S16.

## Telas e botões

| Tela | O que é | Botões principais |
|---|---|---|
| **S40a** Painéis | dois painéis lado a lado, cada um com a pasta, o tamanho e a contagem de itens de subpastas | ↑↓ move · L1/R1 painel esquerdo/direito · A entra/abre · X marca · L2/R2 pula 8 linhas · Y ações · SELECT buscar · START exibir · B pasta acima (na raiz de um atalho, do cartão ou em `/`, abre Locais) |
| **S40b** Locais | ATALHOS (Jogos, BIOS, Ports, Músicas, Vídeos, Configurações, 2º cartão, Pendrive, Sistema, e **Lixeira** no fim quando ela tem algo), FAVORITOS, RECENTES e o ARMAZENAMENTO de cada cartão | ‹› coluna · ↑↓ · A abre no painel · Y favorita · B sai do Arquivos |
| **S40c** Ações | menu sobre os painéis: Copiar, Recortar, Colar aqui, Renomear, Apagar…, Novo arquivo ›, Nova pasta, Permissões, Propriedades, favoritos | A escolhe · B fecha; linhas indisponíveis ficam apagadas e o motivo aparece no rodapé |
| **S40d** Novo arquivo | submenu: Texto `.txt`, Script `.sh` (`#!/bin/bash`, executável), Configuração `.cfg`/`.ini`, Lista de discos `.m3u` | A ou › escolhe · ‹ ou B volta |
| **S40e** Progresso | "Copiando/Movendo N itens", arquivo atual, barra total, velocidade e tempo que falta; só aparece depois de 150 ms | B cancela |
| **S40f** Conflito | "Já existe no destino": o que chega × o que está lá; Substituir (Mesclar para pastas), Manter os dois, Pular | A escolhe · X "Aplicar a todos" · B cancela tudo |
| **S40g** Apagar | "Apagar N itens?": Mover para a lixeira, Apagar definitivamente, Cancelar (foco inicial) | A · B |
| **S40h** Editor | editor de texto com números de linha, cores por tipo (shell, ini/cfg) e teclado na tela; também lê o teclado físico | START salva · L1 desfaz · R1 busca e substitui · SELECT vai para a linha · A/Y teclado · X menu (Copiar e colar) · L2/R2 selecionam · B sai (pergunta se há mudanças) |
| **S40i** Permissões e propriedades | grade 3×3 (dono, grupo, outros × ler, gravar, executar), octal, dono e grupo; tipo, tamanho, local, datas e SHA-256 | A liga/desliga · X aplica · Y calcula o SHA-256 (só arquivos) · B volta |
| **S40j** Lixeira | itens com origem e data de exclusão | A restaura · X marca · Y esvazia (pergunta) · B volta |
| **S40k** Buscar | teclado de busca e, depois, os resultados em tela cheia, chegando enquanto a busca roda | A abre a pasta do resultado no painel · SELECT nova busca · B cancela e volta |
| **S40l** Exibir | folha no estilo do S40c: ordenação (A de novo inverte ↑/↓), arquivos ocultos, Selecionar tudo, Inverter seleção, Locais e Lixeira | A escolhe · B fecha |
| **S40m** Aviso de configuração | antes de editar algo em `/storage/.config`: Editar mesmo assim (cria `<nome>.bak`), Só ler, Cancelar (foco inicial) | A · B |
| **S40n** Saída do script | executa o script e mostra a saída ao vivo | B cancela/volta |
| **S40o** Nome | teclado de nomes para renomear e criar (recusa os nomes ilegais do sistema de arquivos do destino) | como o teclado de nomes do S16 |
| **S40q** Buscar e substituir | barra sobre o editor: Buscar, Substituir, Diferenciar maiúsculas, Anterior, Próximo, Substituir tudo (um passo de desfazer) | R1 abre |

Abrir arquivos (A no S40a): pasta entra; texto abre no S40h (S40m antes, se for
de `/storage/.config`); script e executável perguntam "Ver a saída aqui / Em
tela cheia / Editar / Cancelar"; arquivo compactado, lista de reprodução,
rádio, áudio e vídeo abrem como no S16; PDF, imagem e outros abrem as
propriedades (S40i).

## A lixeira

Cada sistema de arquivos tem a sua lixeira, no formato do XDG:
`<raiz do cartão>/.Trash-0/files/<nome>` guarda o que foi apagado e
`<raiz>/.Trash-0/info/<nome>.trashinfo` guarda o caminho de origem e a
`DeletionDate`. Mover para a lixeira é um `rename` (instantâneo, sem copiar);
por isso a lixeira é por cartão, e um local sem lixeira (por exemplo `/boot`,
`/flash` ou um sistema de arquivos só de leitura) mostra "Sem lixeira neste
local" e oferece só "Apagar definitivamente". A pasta `.Trash-0` nunca aparece
nas listagens.

- **Esvazia sozinha:** o que está na lixeira há mais de **30 dias** sai
  automaticamente, **no máximo uma vez por dia** (marca em
  `/storage/.config/arquivos/trash-purge`), num trabalhador em segundo plano e
  **nunca enquanto uma cópia ou movimentação roda**. Item sem data legível
  nunca é apagado sozinho, e com o relógio antes de 2026-01-01 nada é apagado.
- **Restaurar** devolve ao caminho de origem; se já existe um arquivo lá, vem a
  pergunta do S40f. Um item cuja origem sai da raiz do cartão não é restaurado.
- **Locais** mostra a linha **Lixeira** no fim dos ATALHOS quando ela não está
  vazia.
- Links simbólicos dentro da lixeira são removidos, nunca seguidos; uma pasta
  `.Trash-0` que seja um link, ou de outro dispositivo, não é usada.

## Limites dos sistemas de arquivos

- **FAT32 (vfat):** um arquivo não passa de **4 GiB − 1**; o Arquivos avisa
  antes de copiar. Nomes têm regras próprias (caracteres proibidos, tamanho): o
  teclado de nomes recusa o que o destino não aceita.
- **exFAT, FAT32 e NTFS:** **não guardam permissões, dono nem o bit de
  execução**, e não têm links simbólicos. Em S40i a grade fica apagada com
  "Este cartão (exFAT) não guarda permissões nem dono"; um script novo criado
  ali não ganha o bit de execução (a lista diz "sem bit de execução neste
  cartão"). Copiar um link para esses cartões é recusado.
- **Somente leitura:** um cartão montado só para leitura, ou uma pasta
  protegida (`/boot`, `/flash`, a raiz, o sistema), recusa as mudanças e o
  motivo aparece no rodapé; ler e copiar a partir dali continuam valendo.
- Cópias, movimentações e a lixeira não cruzam o que o S16 já proibia
  (`refuse_mounts`, pastas críticas): o caminho do S16 não mudou.

## Limites e caches

| Coisa | Limite |
|---|---|
| Itens de uma listagem | 4096 (`files::MAX_ENTRIES`); acima disso a lista é cortada e um aviso aparece |
| Subpastas com tamanho/contagem | 256 (`COUNTED_DIRS`), cada uma lendo até 4096 itens, sem seguir links |
| Resultados da busca | 2000 ("N encontrados (limite 2000)") |
| Recentes | 20 |
| Favoritos | 50 |
| Lixeira | listagem de até 1000 itens por cartão (leitura de até 20 000 nomes) |
| Saída de um script | 256 KiB (anel; linhas cortadas em 16 KiB) |
| Desfazer do editor | 500 passos ou 4 MiB |
| Arquivo aberto no editor | até 2 MiB; um arquivo maior não abre no editor |
| Propriedades de uma pasta | soma até 100 000 itens e então mostra "mais de …" |
| Estado salvo | `/storage/.config/arquivos/state.toml` (pastas dos painéis, ordenação, ocultos, favoritos, recentes), gravado por um trabalhador, de forma atômica |

Copiar grava num arquivo temporário e troca no fim, descarrega o disco a cada
32 MiB em paralelo com a leitura (a mesma velocidade do S16) e pode ser
cancelada a qualquer momento (B).
