# Telas de boot do ArcherOS

A tela de boot é a animação que o aparelho mostra do momento em que liga até
o launcher abrir. Qualquer pessoa pode fazer uma, usar a partir do cartão de
jogos ou publicar na loja em **Configurações › Aparência › Tela de boot**
(launcher 0.25.0).

## Usar a própria tela

Copie um arquivo para a pasta `bootscreens` do cartão de jogos
(`/storage/roms/bootscreens`, ou a do segundo cartão) e abra a aba **Instaladas**:

- o `.zip` que o conversor faz, com todos os tamanhos;
- ou um `.anim` avulso que caiba na tela do aparelho.

A tela escolhida é copiada para a memória interna
(`/storage/.config/boot-screen/`): trocar de cartão não a muda. Escolher
**ArcherOS** volta à original. **Testar** (Y) mostra a animação em tela cheia,
como ao ligar; qualquer botão volta.

## Fazer uma tela

O modelo [archr-boot-screen-template](https://github.com/archr-linux/archr-boot-screen-template)
faz tudo no GitHub: troque a arte, edite o `boot-screen.toml` e crie uma tag.
A Action converte e publica. No computador, o mesmo conversor roda com
`build.py` ([archr-boot-screen-tools](https://github.com/archr-linux/archr-boot-screen-tools)).

O caminho recomendado é um **SVG animado** com CSS ou `<animate>`: fica nítido
em todos os tamanhos e pesa pouco. Também valem vídeo, GIF, WebP animado e
imagens numeradas.

```toml
name = { en = "Cartridge", pt_BR = "Cartucho" }   # ou name = "Cartridge"
description = { en = "…", pt_BR = "…" }            # opcional, até 200 letras
author = "seu nome"
version = "1.0"
license = "CC BY 4.0"

[animation]
intro = 1.8      # segundos tocados uma vez (0 a 6)
loop = 3.0       # segundos repetidos até o sistema abrir (até 6)
fps = 25         # até 30
```

- Desenhe em 640×480. O que passa da caixa dos lados (de x −107 a 747)
  aparece nas telas 16:9.
- Deixe calmos os 12% de baixo: o sistema escreve ali as etapas da
  inicialização.
- Nas telas em que sobra espaço (720×720 ou 854×480, por exemplo), cada linha
  continua para os lados com a cor da sua borda; acima e abaixo da arte vale a
  cor do canto esquerdo. A faixa do texto, embaixo, usa a cor da borda
  esquerda logo acima dela. Bordas de cor lisa não deixam emenda.
- O fim da repetição precisa levar de volta ao começo dela.

## Limites

| O quê | Até |
|---|---|
| Cada tamanho | 4 MB |
| Entrada e repetição | 6 s cada |
| Quadros por segundo | 30 |
| Peso na inicialização | 15% de um núcleo do RK3326 |

O peso vem do que muda por segundo: `0,49 × telas redesenhadas +
1,89 × telas de pixels trocados` (linhas entre a primeira e a última que
mudaram contam como redesenhadas). O conversor e o launcher fazem a mesma
conta e recusam o que passa; um arquivo incompleto nunca chega a ser usado.

## Publicar na loja

A loja lista os repositórios públicos do GitHub com o tópico
**`archr-boot-screen`** que tenham uma *release* com:

| Arquivo | |
|---|---|
| `boot-screen.toml` | obrigatório |
| `640x480.anim`, `480x360.anim`, `720x540.anim`, `1024x768.anim` | telas 4:3 |
| `640x360.anim`, `480x270.anim`, `720x404.anim`, `1024x576.anim` | telas 16:9 |
| `preview.png` | a capa |
| `<nome>-<versão>.zip` | tudo junto, para o cartão |

O aparelho baixa só o tamanho da própria tela, confere o SHA-256 que o GitHub
informa e toca a animação inteira antes de aceitar.

## Formato `.anim` (versão 2)

Cabeçalho de 26 bytes, little-endian: `ARAN`, versão (u8 = 2), quadros por
segundo (u8), largura, altura, quadros da entrada, quadros da repetição (u16),
reservado (u32 = 0), bytes comprimidos da entrada e da repetição (u32). Depois,
dois fluxos zstd. Cada quadro é `u32` com o número de trechos e, por trecho,
`u16` linha, coluna e comprimento, seguidos dos pixels RGB565. O primeiro
quadro de cada fluxo traz a imagem inteira. Nenhum trecho é vazio, e um quadro
não escreve mais pixels do que a tela tem. Dentro de um `.zip`, cada arquivo
tem o tamanho que o nome dele diz.
