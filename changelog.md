# Changelog

## Regras deste arquivo
- Máximo de 300 linhas. Entrada mais nova no topo, uma seção por data (`## DD/MM/AAAA`), sem data repetida.
- Até 14 dias: detalhado. O que mudou, por que e o componente-chave, em até 3 frases por item.
- De 15 dias a 2 meses: uma linha por item, só o que mudou. Itens pequenos do mesmo dia se juntam numa linha.
- Mais de 2 meses: uma seção por mês (`## MM/AAAA`) com até 5 linhas de marcos.
- A cada entrada nova, rebaixe o que mudou de faixa. Passou de 300 linhas: condense primeiro a faixa mais antiga.
- Nada de narrativa de depuração, lista de testes ou prova ao vivo: isso vai no commit.
- Só entra o que já tem commit. O que falta fica em [`backlog.md`](./backlog.md).

## 24/12/2026
- Prédios em 3D sobre o relevo do Recife, arredores e Fernando de Noronha, com a altura da fonte. Sem altura na fonte, aparecem em cinza com 3 m, e a tela avisa. Carregam conforme a distância, e a tecla B liga e desliga (`earth-core::buildings`, `earth-viewer/src/buildings.rs`).
- Desenho separado em camadas, um arquivo por assunto, para as próximas etapas andarem sem disputar os mesmos arquivos (`earth-viewer/src/layers`).
- Fluidez: de cerca de 20 para 60 FPS voando sobre o Recife em tela cheia. O programa desenha oito vezes menos triângulos, prepara o relevo em volta da câmera e à frente do voo, e envia os blocos aos poucos para não engasgar ao girar (`earth-core::lod`, `uploader.rs`).
- Modo helicóptero, que mantém a altura sobre o chão e desvia dos morros, e passeio automático pelo litoral, pelo Capibaribe e pelos morros do Recife, na lista de lugares (`helicopter.rs`).
- Ícone na janela, na barra de tarefas e no executável (`build.rs`, `window.rs`).
- Relevo de uma medida a cada 19 m para o Everest, o Rio de Janeiro e o Aconcágua, gerado da fonte de 30 m. O gerador passa a aceitar qualquer região do mundo (`pipelines/terrain/regional`).
- Primeira versão do programa: a Terra dentro do sistema solar, com Sol, Lua e os oito planetas em tamanho e posição reais, órbitas e viagem até cada astro (`crates/earth-viewer`, `earth-core::solar`).
- Relevo real dos continentes e do fundo do mar, em blocos carregados conforme a distância, sempre em altura real por padrão. O planeta tem uma medida a cada 611 m; Recife e Fernando de Noronha, uma a cada 19 m, gerada de uma fonte de 30 m (`pipelines/terrain/global`, `pipelines/terrain/regional`).
- Data e hora reais por padrão: dia e noite pelo Sol, fase da Lua e maré astronômica teórica, com controles para pausar, acelerar e voltar para agora (`clock.rs`, `earth-core::tide`).
- Câmeras em órbita, voo livre e no chão, menu de visualização, lista de lugares, superfície do mar e céu (`camera.rs`, `menu.rs`, `places.rs`).
- Núcleo separado da parte gráfica: coordenadas WGS84, blocos, malhas, nível de detalhe e tempo ficam em `earth-core`, sem dependência de janela ou placa de vídeo.
- Dados de clima, neve e gelo atuais: previsão da NOAA e gelo marinho observado por satélite (OSI SAF). Ainda não aparecem na tela (`pipelines/weather`).
- Mapa de ruas e lugares do OpenStreetMap para Recife e Fernando de Noronha. Ainda não aparece na tela (`pipelines/streets`).
- Rios e lagos do mundo (Natural Earth) e das duas regiões (OpenStreetMap), e máscaras que separam terra e água. Ainda não aparecem na tela (`pipelines/rivers`, `pipelines/water`).
- Cada assunto passa a ter o mesmo nome em todas as pastas: o relevo fica em `pipelines/terrain/global` e `pipelines/terrain/regional`, e a máscara de água do planeta em `data/water`.
- Nomes de 71.850 lugares do mundo, em português quando a fonte tem: países, estados, cidades, ilhas, picos e mares. Ainda não aparecem na tela (`pipelines/places`).
- Ícone do projeto com o perfil real do Mauna Kea, do fundo do mar ao pico. (`assets/icon`).
- READMEs alinhados ao documento de visão, com o globo como primeira fase, e regras do projeto em `CLAUDE.md`: código em inglês, telas em português e só código e documentação no Git.
