# Backlog

## Regras deste arquivo
- Lista o que falta fazer e o status. Ao concluir um item, com commit, ele sai daqui e entra no [`changelog.md`](./changelog.md).
- Status: **Em andamento**, **Pronto para começar**, **Aguardando** (com o motivo) ou **Decidido não fazer agora**.
- A ordem da tabela é a ordem de execução. Pedido novo entra no mesmo dia, mesmo sem data para começar.
- Item em andamento aparece também em "Em andamento agora", com a conta e a sessão que o executam.

Última atualização: 24/12/2026, 19h54.

> **Trava, por decisão do usuário (24/12/2026):** o que já está rodando vai até o fim, mas nada novo começa antes de o desenho ser separado em camadas (item 0). A água só começa depois da separação, na mesma tarefa.

## Em andamento agora

| Item | Conta | Sessão | Feito | Falta |
|---|---|---|---|---|
| Água: rios, mar, mouse, setas e lugar no helicóptero (itens 1 a 7) | Debian, começa às 21h12 | `Earth water`, Sonnet médio | Leitura dos dados no código principal, sem commit | Tudo na tela |
| Prédios de Recife e Fernando de Noronha | Windows | Subagente com Sonnet | Noronha gerada | Gerar o Recife e verificar |

## Na tela

| # | Item | Status |
|---|---|---|
| 0 | Separar o desenho em camadas, um arquivo por assunto (`layers/water.rs`, `buildings.rs`, `streets.rs`, `weather.rs`), para as etapas andarem em paralelo | **Em andamento**, primeira parte da tarefa do Debian |
| 1 | Rios e lagos visíveis em qualquer maré e hora do dia. Hoje os rios do Recife somem na maré baixa | **Em andamento** |
| 2 | Mar com ondas pelo vento de hoje, reflexo do Sol e cor pela profundidade real | **Em andamento** |
| 3 | Mouse no estilo "agarrar e puxar", com opção de inverter | **Em andamento** |
| 4 | Setas virando a câmera, e outras teclas para a hora | **Em andamento** |
| 5 | Tecla única para voltar tudo ao normal | **Em andamento** |
| 6 | Abrir direto em um lugar no modo helicóptero. Hoje o lugar é ignorado | **Em andamento** |
| 7 | Aviso na tela dos erros conhecidos dos dados, como o Morro do Pico | **Em andamento** |
| 8 | Ruas, avenidas e nomes de cidades, bairros e lugares | **Aguardando** a separação em camadas |
| 9 | Terra girando vista do espaço, com a câmera fixa nas estrelas | **Aguardando** a separação em camadas |
| 10 | Clima, nuvens, neve e gelo atuais | **Aguardando** a separação em camadas |
| 11 | Prédios em 3D sobre o relevo | **Aguardando** os dados |
| 12 | Vegetação | **Aguardando** os dados |
| 13 | Medir a fluidez da versão final com a placa de vídeo livre. A última medição completa foi antes dos ajustes finais | **Pronto para começar** |

## Dados

| Item | Status |
|---|---|
| Prédios de Recife e Fernando de Noronha, com altura só quando a fonte informar | **Em andamento** |
| Leitura de clima, água, ruas, rios e ondas no `earth-core` | **Aguardando** entrar junto com a etapa da água |
| Vegetação: escolher a fonte e gerar | **Pronto para começar** |
| Relevo do planeta na resolução completa da fonte, cerca de 460 m | **Aguardando** espaço em disco |
| Maré medida, com atlas de marés, no lugar da teórica | **Pronto para começar** |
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
| Servidor público de ruas não serve para produto comercial | `pipelines/streets/download.py` | 8 | 9 | 4 | 288 |
| Rios diferentes com o mesmo código, o que pode trocar nomes | `pipelines/rivers/natural_earth.py` | 5 | 9 | 6 | 270 |
| Emenda entre o relevo regional e o global | `crates/earth-viewer` | 8 | 8 | 4 | 256 |
| Degraus de 1 m em áreas planas | formato dos blocos de relevo | 6 | 8 | 4 | 192 |
| Everest com 8.737 m, e o real tem 8.849 m. Falta registrar o erro nos dados | `data/regions/everest` | 6 | 10 | 3 | 180 |
| Morro do Pico com 210 m, e o real tem 323 m. Mantido por decisão do usuário | `data/regions/fernando_de_noronha` | 9 | 10 | 2 | 180 |
| Detalhe menor perto dos polos, mantido para poupar desempenho | `crates/earth-core/src/lod.rs` | 2 | 9 | 6 | 108 |
