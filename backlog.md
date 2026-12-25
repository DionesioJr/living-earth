# Backlog

## Regras deste arquivo
- Lista o que falta fazer e o status. Ao concluir um item, com commit, ele sai daqui e entra no [`changelog.md`](./changelog.md).
- Status: **Em andamento**, **Pronto para começar**, **Aguardando** (com o motivo) ou **Decidido não fazer agora**.
- A ordem da tabela é a ordem de execução. Pedido novo entra no mesmo dia, mesmo sem data para começar.
- Item em andamento aparece também em "Em andamento agora", com a conta e a sessão que o executam.

Última atualização: 25/12/2026, 2h50.

## Em andamento agora

| Item | Conta | Sessão | Feito | Falta |
|---|---|---|---|---|
| Cor real dos prédios (item 14) | Debian | Subagente de `conta-professor` | Iniciado | Escolher a fonte, gerar e desenhar |
| Céu com estrelas, nuvens e astros (itens 10 e 15) | Debian | Subagente de `conta-professor` | Iniciado | Dados, desenho e ligação na tela |
| Vegetação (item 12) | Debian | Subagente de `conta-professor` | Iniciado | Dados, desenho e ligação na tela |
| Maré medida | Debian | Subagente de `conta-professor` | Iniciado | Dados, validação e ligação na tela |
| Débitos de rios, ruas e nomes | Debian | Subagente de `conta-professor` | Iniciado | Corrigir, conferir e trocar os dados |
| Areia da praia contada como mar | Debian | Subagente de `conta-professor` | Iniciado | Corrigir a máscara e medir |
| Relevo do Recife sem a altura dos prédios | Debian | `conta-professor` | Dados gerados e validados em `terrain_ground` | Trocar pela pasta `terrain`, junto com as outras entregas, e conferir na tela |
| Prédios de Recife e Fernando de Noronha: gerador dos dados | Windows | Subagente com Sonnet | Dados em uso na tela. Noronha verificada | Terminar a verificação do Recife e fazer o commit de `pipelines/buildings` |

## Na tela

| # | Item | Status |
|---|---|---|
| 20 | Em voo livre, mover o mapa para cima e para baixo redesenha partes que já estavam prontas. Pedido em 25/12/2026 | **Pronto para começar**. Causa provável: a qualidade automática encolhe e aumenta o alcance (`quality.rs`), e o relevo volta ao bloco grosseiro quando falta um pedaço (`lod.rs`) |
| 9 | Terra girando vista do espaço, com a câmera fixa nas estrelas | **Pronto para começar** |
| 10 | Nuvens atuais | **Em andamento** |
| 12 | Vegetação | **Em andamento** |
| 13 | Medir a fluidez da versão final com a placa de vídeo livre. A água nova parece custar uns 7 ms por quadro, a confirmar | **Aguardando** o fim das tarefas em andamento |
| 24 | Conferir na janela o mouse, as setas, o Backspace e as ondas em movimento | **Pronto para começar** |
| 14 | Cor real dos prédios, onde houver fonte pública. Pedido em 24/12/2026 | **Em andamento** |
| 15 | Céu com estrelas, Sol, Lua e planetas nas posições reais. Pedido em 24/12/2026 | **Em andamento** |
| 19 | Neve e gelo atuais | **Pronto para começar** |
| 21 | Pista de pouso, pistas de táxi e pátio dos aeroportos do Recife e de Noronha. Pedido em 25/12/2026 | **Pronto para começar** |
| 22 | Faixas pintadas, número de faixas e calçadas nas ruas. Sem informação na fonte, fica sem desenho ou marcado como estimativa. Pedido em 25/12/2026 | **Aguardando** o item 21 |
| 23 | Ruas e cidades do resto do mundo. Pedido em 25/12/2026 | **Aguardando** a escolha da fonte e espaço em disco |

## Dados

| Item | Status |
|---|---|
| Prédios de Recife e Fernando de Noronha, com altura só quando a fonte informar | **Aguardando** a verificação do gerador |
| Vegetação: escolher a fonte e gerar | **Em andamento** |
| Relevo do planeta na resolução completa da fonte, cerca de 460 m | **Aguardando** espaço em disco |
| Maré medida, com atlas de marés, no lugar da teórica | **Em andamento** |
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
| Galerias subterrâneas do Recife (84 km) aparecem como rio aberto | `pipelines/rivers/openstreetmap.py` | 6 | 9 | 8 | 432 |
| Crédito do gelo marinho não cita o GFS, usado onde falta satélite | `earth-core`, leitura do clima | 6 | 9 | 8 | 432 |
| Um nome só por oceano, longe de quem olha o hemisfério norte | `pipelines/places/build.py` | 5 | 9 | 8 | 360 |
| Nomes de lugares repetidos no mapa de ruas | `pipelines/streets/build.py` | 6 | 8 | 7 | 336 |
| Teste da água com dados reais falhando | `crates/earth-core/src/water_layer.rs` | 7 | 9 | 5 | 315 |
| Qualidade escolhida não fica salva ao fechar | `crates/earth-viewer/src/quality.rs` | 5 | 9 | 7 | 315 |
| Servidor público de ruas não serve para produto comercial | `pipelines/streets/download.py` | 8 | 9 | 4 | 288 |
| Alturas de prédios suspeitas na fonte, como 26 andares com 2,87 m | `pipelines/buildings/build.py` | 6 | 8 | 6 | 288 |
| Rios diferentes com o mesmo código, o que pode trocar nomes | `pipelines/rivers/natural_earth.py` | 5 | 9 | 6 | 270 |
| Emenda entre o relevo regional e o global | `crates/earth-viewer` | 8 | 8 | 4 | 256 |
| Areia da praia contada como mar | `data/regions/recife/water` | 6 | 9 | 4 | 216 |
| Degraus de 1 m em áreas planas | formato dos blocos de relevo | 6 | 8 | 4 | 192 |
| Noronha e parte de Olinda sem nenhuma altura de prédio | `data/regions` | 7 | 9 | 3 | 189 |
| Casas menores somem a partir de 5 km, para manter a fluidez | `crates/earth-viewer/src/buildings.rs` | 4 | 9 | 5 | 180 |
| Everest com 8.737 m, e o real tem 8.849 m. Falta registrar o erro nos dados | `data/regions/everest` | 6 | 10 | 3 | 180 |
| Morro do Pico com 210 m, e o real tem 323 m. Mantido por decisão do usuário | `data/regions/fernando_de_noronha` | 9 | 10 | 2 | 180 |
| Engasgo isolado ao carregar em voo | `crates/earth-viewer/src/tile_stream.rs` | 6 | 5 | 5 | 150 |
| Relevo já inclui parte da altura dos prédios, que podem ficar altos demais | `data/regions/recife/terrain` | 7 | 7 | 3 | 147 |
| Nomes visíveis através dos prédios | `crates/earth-viewer/src/viewer/labels.rs` | 4 | 9 | 4 | 144 |
| Detalhe menor perto dos polos, mantido para poupar desempenho | `crates/earth-core/src/lod.rs` | 2 | 9 | 6 | 108 |
