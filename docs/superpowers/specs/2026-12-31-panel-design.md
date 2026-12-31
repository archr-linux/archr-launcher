# Painel do ArcherOS no navegador: desenho

Data: 2026-12-31. Base: launcher 0.22.3. Maquete aprovada pelo Douglas em
31/12: `docs/panel/maquete/index.html`. A maquete é o contrato visual.

## Para quê

Hoje "Servidor HTTP" (Configurações, Rede) abre uma lista crua de arquivos.
Quem tem um R36S quer mandar jogos do celular ou do PC sem tirar o cartão, e
ver o console de longe: o que está rodando, bateria, espaço, tempo jogado. O
pedido foi um painel "tipo o do MuOS", escopo completo, com a cara do ArcherOS.

## O que ele faz

Seis telas e a entrada, como na maquete: Início, Arquivos, Jogando agora,
Tempo de jogo, Sistema, Tela do console.

Decisões do Douglas (31/12):

1. A Tela do console **só mostra a imagem**. Sem botões clicáveis no desenho
   e sem teclado: o trecho "Controle daqui" da maquete sai.
2. Durante um jogo, ficam só o estado e a tela, em ritmo lento. Enviar,
   apagar, mover, copiar e renomear ficam pausados, com aviso na página.
3. Arquivos mostra Jogos, BIOS, Saves, Capturas, Temas, Músicas e o segundo
   cartão. As pastas internas ficam numa opção avançada, desligada por padrão.
4. A página sai no idioma do sistema (`system.language`), nos 6 idiomas do
   launcher. Trocar o idioma no console muda a página no próximo carregamento.

Fora desta versão: controlar o console, editar arquivos de texto, conta por
pessoa, acesso pela internet, HTTPS.

## O que não pode acontecer

- Um jogo ficar mais lento por causa do painel. Critério: mesma cena, com e
  sem o painel aberto, diferença dentro do ruído; senão a tela remota em jogo
  sai da versão.
- Um envio interrompido deixar arquivo pela metade, ou sobrescrever algo.
- Alguém na rede sem a senha ler, gravar ou apagar qualquer coisa.
- Tirar o que o servidor de hoje faz. Quem usa a porta 80 com usuário e senha
  continua podendo ver, enviar e baixar em `/storage` (opção avançada).

## Caminhos considerados

| Caminho | Prós | Contras |
|---|---|---|
| **A. Programa novo em Rust, `archr-panel`, no workspace do launcher (escolhido)** | Reaproveita o servidor do Wi-Fi Transfer (limites, bloqueio de tentativas, gravação sem sobrescrever), os catálogos de idioma e o índice de jogos; memória pequena | Mais código nosso |
| B. Aumentar o `simple-http-server` | Já está no sistema | Base antiga; sem idioma, sem jogos; todo o painel viraria patch |
| C. Um gerenciador pronto (File Browser e parecidos) | Arquivos resolvidos | Dezenas de MB de memória, sem jogos nem tela, outra cara |

## Como funciona

**Programa.** `archr-panel`, um binário com a página embutida (HTML, CSS, JS,
ícones, o desenho do R36S). HTTP/1.1 próprio sobre `std::net`, como no Wi-Fi
Transfer, sem runtime assíncrono. Até 16 conexões ao mesmo tempo; cheio, as ociosas cedem lugar.

**Ligar e desligar.** A mesma chave de hoje, `simplehttp.enabled`, e o mesmo
marcador `simplehttp.conf`: quem já usa não precisa mexer em nada. O nome nas
Configurações passa a "Painel no navegador", com o endereço embaixo. A unidade
nova conflita com `simple-http-server.service`, que deixa de ser iniciada.
Porta 80. Desligado, não há processo.

**Endereço.** `http://archr.local` durante um jogo deixaria de responder,
porque o sistema desliga o avahi para o jogo. Por isso o painel, ao receber
uma visita pelo nome, manda o navegador para o IP. A sessão nasce já no IP e
sobrevive ao jogo.

**Entrada.** A senha é a do sistema (`root.password`). A comparação leva
sempre o mesmo tempo; tentativas erradas esperam cada vez mais
(`Throttle` do Wi-Fi Transfer). A sessão é um cookie `HttpOnly`,
`SameSite=Strict`, aleatório, de 12 h sem uso, guardado só na memória. Trocar
a senha derruba as sessões. Com a senha de fábrica, a página avisa e diz onde
trocar. A senha viaja sem cifra na rede local, como hoje; a página diz isso.

**Quem pode falar com ele.** Só endereços privados, de enlace local ou do
próprio aparelho. O `Host` tem de ser o IP ou o nome do console (contra DNS
rebinding). Toda ação que muda algo é `POST` com `Origin` do próprio painel.

**Arquivos.** Cada lugar é uma raiz conhecida; todo caminho é resolvido e tem
de continuar dentro da raiz, com links seguidos antes da checagem. Envio: vai
para `.<nome>.part` e recebe o nome final só completo; nome repetido vira
"nome (1)", como no Archer Player. Sem limite de tamanho além do espaço livre, com 64 MB de reserva
(FAT32: 4 GB por arquivo, avisado antes de enviar). Baixar aceita pedaços
(`Range`), e uma seleção vira um `.zip` sem compressão, gerado enquanto baixa.
Apagar pede confirmação e não segue links. Copiar e mover entre cartões
mostram progresso e podem ser cancelados. Jogo novo: ao fim do envio, o
launcher é avisado para reler aquela pasta.

**Estado.** Lido sob pedido, nunca em laço: bateria, temperatura, frequências,
espaço, memória, versão, jogo atual (`/run/archr/current-game`), vezes jogado e
tempo (`gamelist.xml`). Sem página aberta, o painel não gasta processador. Com
a página escondida, ela para de perguntar.

**Tela.** `grim -t jpeg -q 60` do tamanho da tela. Medido no R36S (`.22`,
RK3326, no menu): 72 ms por imagem, ~25 ms de processador, 13 KB. No menu, 2
por segundo; em jogo, 1 a cada 2 s, em baixa prioridade. Um só `grim` por vez,
a mesma imagem para todos os navegadores. Reduzir a imagem custa 5 vezes mais
(398 ms), então ela vai inteira.

**Tempo de jogo.** O console hoje guarda por jogo só quantas vezes ele foi
aberto e a última data (`playcount` e `lastplayed` no `gamelist.xml`). O tempo
não é gravado por ninguém: `playtime` só é lido, e fica zero. O registro novo
alimenta os dois números: ao fim de cada partida, uma linha em
`/storage/.config/archr/playlog.tsv` (início, duração, sistema, caminho), com
corte em 2 anos, e a soma em `playtime` no `gamelist.xml`, que os temas já
sabem mostrar. Tudo conta a partir do update que trouxer o painel; a tela diz
desde quando, e antes disso mostra as vezes jogadas e os últimos jogos.

**Ações.** Capturar a tela (`archr-screenshot`), salvar e fechar o jogo
(`archr-game-save-exit`), baixar relatório, reiniciar, desligar. As três
últimas usam os mesmos caminhos do launcher; reiniciar e desligar pedem
confirmação.

**Jogo aberto.** `archr-game-services` deixa de parar o painel; Samba, avahi e
os demais continuam parando. O painel, com um jogo aberto, responde "pausado"
às ações de arquivo. Um envio em andamento quando o jogo abre é suspenso (o
navegador vê a pausa e continua depois), sem perder o que já chegou.

## Limites de recurso

- Memória: até 8 MB parado, 14 MB com 2 navegadores e um envio.
- Processador: zero sem página aberta.
- Prioridade: `Nice=10`, `IOSchedulingClass=idle`; em jogo, `CPUWeight` baixo.

## Como se prova

- Testes de cada rota com o servidor de verdade em porta local: entrada,
  bloqueio, `Host` e `Origin` errados, caminho fora da raiz por `..`, por link
  e por nome codificado, envio cortado, disco cheio, nome repetido, `Range`.
- Teste que compara as chaves de texto da página com os 6 catálogos.
- Comparação de cada tela com a maquete, em 1280 e 500 px.
- No `.22`: envio de 1 GB com soma conferida; memória por 20 min; a mesma cena
  de jogo com e sem a tela remota aberta.
- No `.16`: entrada, arquivos e tela, sem apertar botões.

## Etapas

1. Base: servidor, entrada, idioma, Início e Sistema.
2. Arquivos completo.
3. Jogando agora, Tela do console, Tempo de jogo e o registro por partida.
4. Pacote, chave nas Configurações, serviço durante o jogo, documentação nos
   dois idiomas do site, medidas nos consoles, update.

O update só sai com as quatro prontas.
