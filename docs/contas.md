# Contas: RetroAchievements e ScreenScraper

Onde cada login fica, o que sobrevive a um reinício e o que backup,
restauração e restauração de fábrica fazem com ele.

## Onde fica

| Dado | Arquivo | Modo |
|---|---|---|
| Usuário e token do RetroAchievements | `/storage/.config/system/configs/system.cfg` (`global.retroachievements.username` e `.token`) | o do system.cfg |
| Chave da API web do RetroAchievements (opcional) | `/storage/.config/archr-launcher/cheevos-web-key` | 0600 |
| Usuário e senha do ScreenScraper | `/storage/.config/archr-launcher/scraper.toml` | 0600 |

A senha do RetroAchievements nunca é guardada: o login a troca por um token.
A chave da API web fica fora do system.cfg de propósito: o backuptool copia o
system.cfg para o compartilhamento das ROMs, e módulos podem receber chaves do
system.cfg por `config_read`. Nenhum dos dois vê o arquivo da chave.

## Reinício e desligamento

- O estado "conectado" vem só do disco, ao abrir o launcher e ao abrir cada
  página. A rede só atualiza pontos, "membro desde" e o último jogo.
- Toda gravação é atômica e durável: arquivo temporário na mesma pasta,
  `fsync` do arquivo, `rename`, `fsync` da pasta (e das pastas criadas no
  caminho). O system.cfg passa pela trava do archr-config. Um corte de energia
  deixa o arquivo antigo ou o novo, nunca um pela metade.
- Sem rede, tempo esgotado, cota estourada ou serviço fora do ar não apagam
  nada. Um token recusado pelo serviço também não apaga nada: a página mostra
  "Sessão expirada" e pede só a senha, com o usuário já preenchido. Uma chave
  da API nova só é salva depois que o serviço a aceita; uma chave salva que o
  serviço passe a recusar continua salva, marcada como recusada, até ser
  trocada ou removida.
- Só "Sair da conta" apaga o token e a chave da API web do RetroAchievements
  (o nome do usuário fica no system.cfg). O ScreenScraper não tem saída: um
  login novo só substitui o salvo depois que o serviço o aceita.

## Conquistas offline no RetroArch

O modo Casual offline começa desligado. Entre na conta, habilite a opção e
mantenha o Wi-Fi durante a primeira partida de cada jogo. Espere o painel
indicar que o último jogo está pronto antes de jogar sem rede. O painel usa
o cache local mesmo sem chave web. Só os pontos confirmados pelo site entram
nos totais. Os placares e o modo Encore ficam desativados nessas partidas.

O Hardcore usa o servidor oficial. Ativá-lo suspende o modo offline e mantém
a preferência anterior. Desligar a opção ou sair da conta também pausa a fila.
Cada conta tem um banco privado em
`/storage/.local/share/raofflineproxy/<conta>/`. Volte à mesma conta em modo
Casual para retomar o envio. **Tentar de novo** pede nova verificação da rede
e respeita os limites do site. Se o token vencer, entre novamente.

## Backup e restauração (backuptool)

- Novos backups incluem o nome de usuário e as preferências. O sistema
  remove o token e a senha do RetroAchievements, mesmo com Wi-Fi incluído.
  Depois de restaurar, entre novamente. Trate ZIPs antigos como privados.
- A fila, a chave de integridade, `scraper.toml` e `cheevos-web-key`
  ficam fora do ZIP. A restauração preserva a fila local.

## Restauração de fábrica

A restauração completa apaga os dados locais em `/storage`, inclusive a
fila. Antes dela, confirme o envio das conquistas no site. Ao iniciar um
jogo, o sistema passa as opções pelo arquivo temporário do RetroArch.
Em modo offline, o emulador recebe apenas uma credencial local temporária.
