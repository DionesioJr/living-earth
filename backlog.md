# Backlog

## Regras deste arquivo
- Lista o que falta fazer e o status. Ao concluir um item, com commit, ele sai daqui e entra no [`changelog.md`](./changelog.md).
- Status: **Em andamento**, **Pronto para começar**, **Aguardando** (com o motivo) ou **Decidido não fazer agora**.
- A ordem da tabela é a ordem de execução. Pedido novo entra no mesmo dia, mesmo sem data para começar.
- Item em andamento aparece também em "Em andamento agora", com a conta e a sessão que o executam.

Última atualização: 25/12/2026, 11h30.

## Em andamento agora

| Item | Conta | Sessão | Feito | Falta |
|---|---|---|---|---|
| Mouse e teclado como no Google Maps (item 26) | Ubuntu | `Earth maps controls`, Sonnet médio | Iniciado | Mudar, testar e conferir na janela |
| Areia da praia com a cor real (item 27) | Ubuntu | `Earth sand`, Sonnet médio | Iniciado | Escolher a fonte, gerar, desenhar e conferir |
| Capitais do Brasil (item 28) | Ubuntu | `Earth capitals`, Sonnet médio | Iniciado | Piloto no Rio de Janeiro, estimativa e as próximas, conforme o disco |

## Na tela

| # | Item | Status |
|---|---|---|
| 13 | Medir a fluidez da versão final com a tela do Windows desbloqueada. Com a tela bloqueada, até a versão antiga cai para cerca de 25 a 30 FPS | **Aguardando** o usuário no computador |
| 24 | Conferir na janela o mouse, as setas, o Backspace, as ondas em movimento e a Terra girando | **Aguardando** o usuário pedir para abrir o mapa |
| 25 | Conferir na janela que mover o mapa não redesenha mais o que já estava pronto | **Aguardando** o usuário pedir para abrir o mapa |
| 26 | Mouse e teclado com o comportamento do Google Maps: arrastar o mapa, roda aproxima no ponteiro, setas deslocam. Pedido em 25/12/2026 | **Em andamento** |
| 27 | Areia da praia com a cor real, no lugar do verde. Pedido em 25/12/2026 | **Em andamento** |
| 22 | Sentido das avenidas, faixas pintadas, número de faixas e calçadas. Sem informação na fonte, fica sem desenho ou marcado como estimativa. Pedido em 25/12/2026 | **Pronto para começar** quando o item 26 ou o 27 terminar. O sentido já está nos dados, o número de faixas precisa ser baixado |
| 28 | Outras capitais do Brasil. Pedido em 25/12/2026 | **Em andamento**. Todas dependem de liberar disco |
| 21 | Pista de pouso, pistas de táxi e pátio dos aeroportos do Recife e de Noronha. Pedido em 25/12/2026 | **Pronto para começar** |
| 23 | Ruas e cidades do resto do mundo. Pedido em 25/12/2026 | **Aguardando** a escolha da fonte e espaço em disco |
| 29 | Chão da cidade com a cor real, no lugar do verde liso entre prédios e no aeroporto | **Aguardando** o item 27, que cria a base |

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

## Débito técnico

| Item | Onde | I | C | F | Score |
|---|---|---|---|---|---|
| Qualidade escolhida não fica salva ao fechar | `crates/earth-viewer/src/quality.rs` | 5 | 9 | 7 | 315 |
| Previsão das nuvens vale 3 horas e só é atualizada à mão | `pipelines/weather/update.py` | 7 | 9 | 5 | 315 |
| Servidor público de ruas não serve para produto comercial | `pipelines/streets/download.py` | 8 | 9 | 4 | 288 |
| Alturas de prédios suspeitas na fonte, como 26 andares com 2,87 m | `pipelines/buildings/build.py` | 6 | 8 | 6 | 288 |
| Sul e interior do Recife sem cor de telhado, por falta de duas datas de imagem | `pipelines/building_colors/scenes.py` | 6 | 8 | 6 | 288 |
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
| Leitura e texto de data repetidos entre neve e nuvens | `layers/snow.rs`, `layers/clouds.rs` | 2 | 9 | 7 | 126 |
| Detalhe menor perto dos polos, mantido para poupar desempenho | `crates/earth-core/src/lod.rs` | 2 | 9 | 6 | 108 |
