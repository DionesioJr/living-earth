# Backlog

## Regras deste arquivo
- Lista o que falta fazer e o status. Ao concluir um item, com commit, ele sai daqui e entra no [`changelog.md`](./changelog.md).
- Status: **Em andamento**, **Pronto para começar**, **Aguardando** (com o motivo) ou **Decidido não fazer agora**.
- Estar na fila não autoriza começar: cada item espera o usuário pedir. Exceção: os itens do Recife seguem sozinhos.
- A ordem da tabela é a ordem de execução. Pedido novo entra no mesmo dia, mesmo sem data para começar.
- Item em andamento aparece também em "Em andamento agora", com a conta e a sessão que o executam.

Última atualização: 25/12/2026, 12h.

## Em andamento agora

| Item | Conta | Sessão | Feito | Falta |
|---|---|---|---|---|
| Árvores realistas (item 30) | Debian | `Earth trees`, Sonnet médio | Visual aprovado pelo usuário em 25/12/2026: manter o detalhe | Testes, relatório e commit. O que o agente já conseguir aliviar entra junto |
| Fluidez com o FSR da AMD (item 39) | Debian | `Earth fx fsr`, Sonnet médio | Iniciado | Adaptar, medir e juntar |
| Sombras do Sol real (item 34) | Debian | `Earth fx shadows`, Sonnet médio | Iniciado | Adaptar do Bevy, medir e juntar |
| Oclusão de ambiente (item 40) | Debian | `Earth fx ao`, Sonnet médio | Iniciado | Adaptar do XeGTAO, medir e juntar |
| Fachadas realistas (item 32) | Ubuntu | `Earth fx facades`, Sonnet médio | Iniciado | Adaptar do three.js, medir e juntar |
| Céu físico (item 41) | Ubuntu | `Earth fx sky`, Sonnet médio | Iniciado | Adaptar, medir e juntar |
| Oceano natural (item 42) | Windows | `Earth fx ocean`, Sonnet médio | Iniciado | Adaptar, medir e juntar |
| Cor e textura real do chão do Recife (item 33) | Debian | `Earth recife ground`, Sonnet médio | Iniciado | Medir por satélite, gerar e juntar |
| Nomes de comércios e pontos turísticos (item 37) | Debian | `Earth recife poi`, Sonnet médio | Iniciado | Filtrar, desenhar e juntar |
| Comparar com fotos reais do Recife (item 31) | Ubuntu | `Earth recife photos`, Sonnet médio | Iniciado | Lista de diferenças, que vira os próximos itens |

## Na tela

| # | Item | Status |
|---|---|---|
| 13 | Medir a fluidez da versão final com a tela do Windows desbloqueada. Com a tela bloqueada, até a versão antiga cai para cerca de 25 a 30 FPS | **Aguardando** o usuário no computador |
| 24 | Conferir na janela os controles novos (busca por nome, arrastar, roda, duplo clique, setas, + e -), as ondas em movimento e a Terra girando | **Aguardando** o usuário pedir para abrir o mapa |
| 25 | Conferir na janela que mover o mapa não redesenha mais o que já estava pronto | **Aguardando** o usuário pedir para abrir o mapa |
| 30 | Árvores realistas, com volume, folhas, tronco e luz, tendo GTA 6 como referência visual. Pedido em 25/12/2026 | **Em andamento** |
| 43 | Levar as cidades que já existem ao padrão do Recife (`python pipelines/check_city.py`). João Pessoa deve altura dos prédios, relevo sem prédios, telhados, areia e aeroporto. Rio de Janeiro deve o mesmo e as faixas das ruas. Noronha deve altura dos prédios e relevo sem prédios. Pedido em 25/12/2026 | **Aguardando** o usuário pedir para começar |
| 28 | Outras capitais do Brasil | **Parado** por decisão do usuário em 25/12/2026. Rio de Janeiro e João Pessoa existem. Natal ficou pela metade em `data/staging`, sem aparecer no mapa |
| 36 | Usar o que já existe pronto antes de construir, principalmente nas cidades novas. Primeiro passo: altura de prédios do Google Open Buildings 2.5D (CC BY 4.0), que cobre a América Latina. Pedido em 25/12/2026 | **Pronto para começar**, conferindo a precisão no Recife, que tem altura medida |
| 35 | Separar os 4 arquivos que ainda passam de 500 linhas: `viewer.rs` (1.299), `clouds.rs` (867), `hud.rs` e `renderer.rs`. Pedido em 25/12/2026 | **Aguardando** a areia e as árvores, que mexem neles |
| 32 | Fachadas realistas: janelas, varandas e materiais, no lugar das listras. Pedido em 25/12/2026 Nas fotos, os prédios da orla são quase todos brancos, com varandas e vidro. No mapa são todos bege com listras. | **Pronto para começar** |
| 33 | Texturas do asfalto, das calçadas e do chão, com a cor real no lugar do verde liso entre prédios e no aeroporto. Pedido em 25/12/2026 Nas fotos, o chão entre prédios é claro (areia, concreto, terra). No mapa é verde. | **Em andamento** |
| 34 | Sombras projetadas pelo Sol real, que mudam com a hora: prédios, relevo e uma sombra para cada árvore. Compridas de manhã e no fim da tarde, curtas ao meio-dia, sumindo à noite, com sombra fraca da Lua cheia. Pedido em 25/12/2026 | **Em andamento** |
| 31 | Fotos reais do Recife como referência: comparar os mesmos lugares com o mapa e listar as diferenças. Pedido em 25/12/2026 | **Em andamento** |
| 39 | Fluidez: desenhar em resolução menor e ampliar com nitidez, com o FSR 1 da AMD (MIT). Pedido em 25/12/2026 | **Em andamento** |
| 40 | Oclusão de ambiente: cantos e pé dos prédios mais escuros, com o XeGTAO da Intel (MIT). Pedido em 25/12/2026 | **Em andamento** |
| 41 | Céu físico: amanhecer, entardecer e neblina calculados pela atmosfera. Pedido em 25/12/2026 | **Em andamento** |
| 42 | Oceano com ondas naturais, espuma e reflexo, sem as ondinhas artificiais na margem. Pedido em 25/12/2026 | **Em andamento** |
| 37 | Nomes de comércios, serviços e pontos turísticos ao se aproximar, com o Overture Places, livre e offline, em todas as cidades. Dados do Google Maps não entram, por causa dos termos de uso. Pedido em 25/12/2026 | **Em andamento** |
| 23 | Ruas e cidades do resto do mundo. Pedido em 25/12/2026 | **Aguardando** a escolha da fonte e espaço em disco |
| 39 | Mar do Recife: verde claro (131, 163, 138) no lugar do ciano (83, 167, 177), com ondas quebrando e a linha dos recifes. Achado na comparação com fotos, em 25/12/2026 | **Aguardando** o item 27, que mexe na praia |
| 40 | Pontes e viadutos com altura, espessura e pilares. São 2.150 trechos no Recife, hoje rentes ao chão ou finos como fita. Achado na comparação com fotos, em 25/12/2026 | **Pronto para começar** |
| 41 | Telhados com forma: duas águas, cerâmica e arcos dos armazéns do porto. Hoje todos são planos. Achado na comparação com fotos, em 25/12/2026 | **Aguardando** o item 32 |
| 42 | Praças calçadas e margens com muro de cais, como no Marco Zero. Hoje a margem é um verde borrado. Achado na comparação com fotos, em 25/12/2026 | **Aguardando** o item 33 |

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
| 4 arquivos com mais de 500 linhas, separar por responsabilidade: `viewer.rs`, `clouds.rs`, `hud.rs`, `renderer.rs` | `crates/earth-viewer/src` | 7 | 10 | 4 | 280 |
| Rotatórias quase sem setas de sentido | `crates/earth-viewer/src/shaders/streets.wgsl` | 6 | 9 | 7 | 378 |
| Voo livre sem ajuste de velocidade, porque a roda virou zoom. O Shift acelera | `crates/earth-viewer/src/viewer/navigation.rs` | 5 | 8 | 8 | 320 |
| Qualidade escolhida não fica salva ao fechar | `crates/earth-viewer/src/quality.rs` | 5 | 9 | 7 | 315 |
| Árvores detalhadas pesam: cerca de 8 FPS no Parque da Jaqueira, em qualidade média. Aliviar sem perder o visual aprovado | `crates/earth-viewer/src/layers/vegetation.rs` | 9 | 9 | 5 | 405 |
| Previsão das nuvens vale 3 horas e só é atualizada à mão | `pipelines/weather/update.py` | 7 | 9 | 5 | 315 |
| Na busca, a Boa Viagem do Recife aparece em 4º, depois de homônimas, e bairros sem marcação aparecem como "localidade" | `pipelines/places/search_records.py`, `search_brazil.py` | 7 | 8 | 5 | 280 |
| Servidor público de ruas não serve para produto comercial | `pipelines/streets/download.py` | 8 | 9 | 4 | 288 |
| Alturas de prédios suspeitas na fonte, como 26 andares com 2,87 m | `pipelines/buildings/build.py` | 6 | 8 | 6 | 288 |
| Sul e interior do Recife sem cor de telhado, por falta de duas datas de imagem | `pipelines/building_colors/scenes.py` | 6 | 8 | 6 | 288 |
| Objeto cinza sobre a pista do Recife, provavelmente um avião que a fonte contou como prédio | `pipelines/buildings/build.py` | 5 | 8 | 7 | 280 |
| Emenda entre o relevo regional e o global | `crates/earth-viewer` | 8 | 8 | 4 | 256 |
| Limite de memória dos blocos não conta a textura da areia | `crates/earth-viewer/src/layers/tiles.rs` | 3 | 9 | 8 | 216 |
| Píeres e navios atracados em Suape aparecem como areia | `pipelines/ground_cover/build.py` | 5 | 8 | 5 | 200 |
| Praias estreitas falham: Paulista (21% achada) e trechos de Olinda | `pipelines/ground_cover`, fonte de 10 m | 7 | 9 | 2 | 126 |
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
