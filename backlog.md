# Backlog

## Regras deste arquivo
- Lista o que falta fazer e o status. Ao concluir um item, com commit, ele sai daqui e entra no [`changelog.md`](./changelog.md).
- Status: **Em andamento**, **Pronto para começar**, **Aguardando** (com o motivo) ou **Decidido não fazer agora**.
- A ordem da tabela é a ordem de execução. Pedido novo entra no mesmo dia, mesmo sem data para começar.
- Item em andamento aparece também em "Em andamento agora", com a conta e a sessão que o executam.

Última atualização: 25/12/2026, 12h.

## Em andamento agora

| Item | Conta | Sessão | Feito | Falta |
|---|---|---|---|---|
| Areia da praia com a cor real (item 27) | Ubuntu | `Earth sand`, Sonnet médio | Iniciado | Escolher a fonte, gerar, desenhar e conferir |
| Capitais do Brasil (item 28) | Ubuntu | `Earth capitals`, Sonnet médio | Rio de Janeiro: ruas, rios e prédios gerados | Terminar o Rio, estimar as outras e seguir uma por vez |
| Árvores realistas (item 30) | Debian | `Earth trees`, Sonnet médio | Iniciado | Proporção, formas, distância, luz e palmeiras registradas |
| Separar arquivos grandes (item 35) | Debian | `Earth split`, Sonnet médio | Iniciado | Separar por assunto, sem mudar o comportamento, e provar com os mesmos testes |

## Na tela

| # | Item | Status |
|---|---|---|
| 13 | Medir a fluidez da versão final com a tela do Windows desbloqueada. Com a tela bloqueada, até a versão antiga cai para cerca de 25 a 30 FPS | **Aguardando** o usuário no computador |
| 24 | Conferir na janela os controles novos (arrastar, roda, duplo clique, setas, + e -), as ondas em movimento e a Terra girando | **Aguardando** o usuário pedir para abrir o mapa |
| 25 | Conferir na janela que mover o mapa não redesenha mais o que já estava pronto | **Aguardando** o usuário pedir para abrir o mapa |
| 27 | Areia da praia com a cor real, no lugar do verde. Pedido em 25/12/2026 | **Em andamento** |
| 30 | Árvores realistas, com volume, folhas, tronco e luz, tendo GTA 6 como referência visual. Pedido em 25/12/2026 | **Em andamento** |
| 28 | Outras capitais do Brasil. Pedido em 25/12/2026 | **Em andamento**. Uma por vez, conforme o disco |
| 36 | Usar o que já existe pronto antes de construir, principalmente nas cidades novas. Primeiro passo: altura de prédios do Google Open Buildings 2.5D (CC BY 4.0), que cobre a América Latina. Pedido em 25/12/2026 | **Pronto para começar**, conferindo a precisão no Recife, que tem altura medida |
| 35 | Separar os arquivos com mais de 500 linhas. Pedido em 25/12/2026 | **Em andamento**: 10 arquivos livres. Faltam `viewer.rs`, `hud.rs`, `renderer.rs` e `clouds.rs`, que outras tarefas estão mudando |
| 31 | Fotos reais do Recife como referência: comparar os mesmos lugares com o mapa e listar as diferenças. Foto só entra como textura se a licença permitir. Pedido em 25/12/2026 | **Pronto para começar**, depois do item 30 |
| 32 | Fachadas realistas: janelas, varandas e materiais, no lugar das listras. Pedido em 25/12/2026 | **Aguardando** o item 31 |
| 33 | Texturas do asfalto, das calçadas e do chão, com a cor real no lugar do verde liso entre prédios e no aeroporto. Pedido em 25/12/2026 | **Aguardando** os itens 22, 27 e 31 |
| 34 | Sombras dos prédios e das árvores, e luz mais realista | **Aguardando** os itens 30 e 32 |
| 37 | Nomes de comércios, serviços e pontos turísticos ao se aproximar, com o Overture Places, livre e offline, em todas as cidades. Dados do Google Maps não entram, por causa dos termos de uso. Pedido em 25/12/2026 | **Aguardando** o item 32 |
| 23 | Ruas e cidades do resto do mundo. Pedido em 25/12/2026 | **Aguardando** a escolha da fonte e espaço em disco |

## Dados

| Item | Status |
|---|---|
| Relevo do planeta na resolução completa da fonte, cerca de 460 m | **Aguardando** espaço em disco |
| Arquivo original do GEBCO na pasta do jogo, com uma cópia só | **Aguardando** espaço em disco |

## Projeto

| Item | Status |
|---|---|
| Repositório no GitHub e primeiro envio | **Aguardando** o usuário criar e ligar o repositório |
| Versão para navegador | **Decidido não fazer agora** |
| Mapas do Google | **Decidido não fazer agora**: os termos proíbem guardar os dados e misturá-los com outros mapas |
| Cidades 3D do Google ou do Cesium pela internet | **Decidido não fazer**: o programa é todo offline |

## Débito técnico

| Item | Onde | I | C | F | Score |
|---|---|---|---|---|---|
| 14 arquivos com mais de 500 linhas, separar por responsabilidade. Primeiro os livres: `camera.rs` (1.018), `water_layer.rs` (690), `lod.rs` (736), `terrain.rs` (724), `tide_atlas.rs` (712), `buildings.rs` (649), `solar.rs` (599), `snow.rs` (591), `map.rs` (530), `weather.rs` (524). Depois das tarefas em andamento: `viewer.rs` (1.299), `clouds.rs` (867), `hud.rs` (715), `renderer.rs` (589) | `crates/` | 7 | 9 | 6 | 378 |
| Rotatórias quase sem setas de sentido | `crates/earth-viewer/src/shaders/streets.wgsl` | 6 | 9 | 7 | 378 |
| Voo livre sem ajuste de velocidade, porque a roda virou zoom. O Shift acelera | `crates/earth-viewer/src/viewer/navigation.rs` | 5 | 8 | 8 | 320 |
| Qualidade escolhida não fica salva ao fechar | `crates/earth-viewer/src/quality.rs` | 5 | 9 | 7 | 315 |
| Previsão das nuvens vale 3 horas e só é atualizada à mão | `pipelines/weather/update.py` | 7 | 9 | 5 | 315 |
| Servidor público de ruas não serve para produto comercial | `pipelines/streets/download.py` | 8 | 9 | 4 | 288 |
| Alturas de prédios suspeitas na fonte, como 26 andares com 2,87 m | `pipelines/buildings/build.py` | 6 | 8 | 6 | 288 |
| Sul e interior do Recife sem cor de telhado, por falta de duas datas de imagem | `pipelines/building_colors/scenes.py` | 6 | 8 | 6 | 288 |
| Objeto cinza sobre a pista do Recife, provavelmente um avião que a fonte contou como prédio | `pipelines/buildings/build.py` | 5 | 8 | 7 | 280 |
| Emenda entre o relevo regional e o global | `crates/earth-viewer` | 8 | 8 | 4 | 256 |
| Cache do relevo com pouca folga: ao ir longe e voltar, blocos recarregam | `crates/earth-viewer/src/viewer.rs`, `RING_TILES` | 7 | 6 | 6 | 252 |
| Tábua de marés do Recife usada nos testes veio de transcrição, falta conferir no PDF da Marinha | `crates/earth-core/src/tide_atlas.rs` | 4 | 8 | 7 | 224 |
| Degraus de 1 m em áreas planas | formato dos blocos de relevo | 6 | 8 | 4 | 192 |
| Noronha e parte de Olinda sem nenhuma altura de prédio | `data/regions` | 7 | 9 | 3 | 189 |
| Casas menores somem a partir de 5 km, para manter a fluidez | `crates/earth-viewer/src/buildings.rs` | 4 | 9 | 5 | 180 |
| Everest com 8.737 m, e o real tem 8.849 m. Falta registrar o erro nos dados | `data/regions/everest` | 6 | 10 | 3 | 180 |
| Morro do Pico com 210 m, e o real tem 323 m. Mantido por decisão do usuário | `data/regions/fernando_de_noronha` | 9 | 10 | 2 | 180 |
| Terra abaixo de zero longe do mar, até -23 m (4.271 pontos) | `data/regions/recife/terrain` | 5 | 8 | 4 | 160 |
| Engasgo isolado ao carregar em voo | `crates/earth-viewer/src/tile_stream.rs` | 6 | 5 | 5 | 150 |
| Nomes visíveis através dos prédios | `crates/earth-viewer/src/viewer/labels.rs` | 4 | 9 | 4 | 144 |
| Pista do Recife 75 m mais curta no OpenStreetMap que no cadastro (2.932 m e 3.007 m) | `pipelines/airports` | 3 | 9 | 5 | 135 |
| Leitura e texto de data repetidos entre neve e nuvens | `layers/snow.rs`, `layers/clouds.rs` | 2 | 9 | 7 | 126 |
| Detalhe menor perto dos polos, mantido para poupar desempenho | `crates/earth-core/src/lod.rs` | 2 | 9 | 6 | 108 |
