# Earth

[English](./README.md) | **Português (Brasil)**

Uma réplica digital do planeta Terra em escala real e ultra-realista, construída inteiramente a partir de dados públicos existentes e explorável por qualquer pessoa, de qualquer forma: a pé, dirigindo, navegando, voando, mergulhando ou em órbita.

![O planeta visto do espaço, com as nuvens e a luz do momento](./docs/images/planet.jpg)

> Status: em desenvolvimento ativo. O programa roda no Windows e funciona todo offline depois que os dados estão no disco.

| | |
|---|---|
| ![Marco Zero de dia](./docs/images/marco_zero_day.jpg) | ![Marco Zero à noite](./docs/images/marco_zero_night.jpg) |
| Marco Zero, Recife, na altura dos olhos | A mesma praça à noite, com os refletores |
| ![Recife do alto](./docs/images/recife.jpg) | ![Foz do Rio Timbó](./docs/images/timbo_mouth.jpg) |
| Bairro do Recife e o arrecife que dá nome à cidade | Foz do Rio Timbó, em Maria Farinha |

Imagens feitas pelo próprio programa, sem retoque. Dados do mapa: © colaboradores do OpenStreetMap, Overture Maps Foundation, Copernicus, NOAA, GEBCO, GeoNames e Prefeitura do Recife.

## O Que Já Funciona

- **O planeta inteiro:** relevo da terra e do fundo do mar, litoral, rios, lagos, 53 milhões de km de estradas, 2 milhões de semáforos e busca com milhões de lugares.
- **O céu como ele é:** Sol, Lua, estrelas, planetas e marés para a data e a hora, nuvens e neve pela previsão da NOAA.
- **Regiões detalhadas em Pernambuco:** prédios, árvores, ruas com calçada, mobiliário urbano, trilhos e a cor real do chão na região do Recife. João Pessoa, Rio de Janeiro e Fernando de Noronha têm parte disso.
- **Jeitos de olhar:** órbita, voo livre, helicóptero e caminhada, com colisão no chão e nos prédios.
- **O que é estimado aparece como estimado na tela:** onde não há medição, fachadas, plantas e alturas são ilustrativas.

## Como Rodar

É preciso ter o [Rust](https://rustup.rs) (estável) e uma placa de vídeo com Vulkan. Os scripts em Python rodam com o [uv](https://docs.astral.sh/uv/).

```sh
cargo run --release -p earth-viewer
```

Os dados do mapa **não ficam neste repositório** (cerca de 9 GB). Um pacote com os dados prontos para baixar está em preparação. Até lá, a pasta `pipelines/` tem os scripts que baixam e geram cada camada a partir das fontes públicas, uma pasta por assunto, e `pipelines/city_standard.toml` lista as etapas de uma cidade.

| Pasta | O que tem |
|---|---|
| `crates/earth-core` | Geodésia, tempo, relevo, blocos, formatos de dados e geradores de geometria |
| `crates/earth-viewer` | O programa: desenho, câmera, interface e som |
| `pipelines` | Scripts que transformam dados públicos nos arquivos que o programa lê |
| `assets` | Texturas, plantas, sons e a licença de cada um |

Use `earth-viewer --help` para ver as opções, F9 no programa para as configurações e F1 para os créditos.

## Visão

- **Proporções reais.** O planeta é modelado sobre o elipsoide WGS84 (raio equatorial de 6.378.137 m). Uma unidade no motor equivale a um metro no mundo real.
- **Coordenadas reais.** Todo objeto, câmera e veículo é posicionado por latitude, longitude e altitude. Qualquer lugar da Terra pode ser alcançado informando suas coordenadas.
- **Dados reais.** Relevo, fundo do mar, imagens, edificações, vegetação, clima e vento vêm de satélites e bases geoespaciais abertas. A geração procedural a partir desses dados é a base em todo o planeta. Regiões selecionadas podem ser enriquecidas com modelos próprios, que substituem os gerados e mantêm a identidade geográfica de cada objeto.
- **Ultra-realista.** Renderização baseada em física, espalhamento atmosférico, nuvens volumétricas, oceano dinâmico, ciclo dia e noite e clima em tempo real.
- **Explore como quiser.** Do fundo do oceano à órbita baixa, com um modo de transporte para cada situação.

## Formas de Explorar

| Modo | Alcance | Observações |
|---|---|---|
| A pé | Nível do solo | Primeira pessoa, colisão com relevo e edificações |
| Veículos terrestres | Malha viária | Carros, bicicletas e trens seguindo ruas e trilhos reais (OpenStreetMap) |
| Embarcações | Oceanos, rios, lagos | Flutuação guiada por dados de ondas e correntes |
| Aeronaves | 0 a ~20 km | Aviões, helicópteros e planadores, com campos de vento reais |
| Mergulho | Superfície ao fundo do mar | Batimetria, atenuação da luz, visibilidade subaquática |
| Submarino | Até ~11 km de profundidade | Exploração completa das fossas oceânicas |
| Câmera livre / órbita | Até o espaço | Transição contínua do nível da rua ao globo inteiro |

## Arquitetura em Camadas

O planeta é construído em camadas independentes e empilháveis. Cada camada tem sua fonte de dados, sua pirâmide de tiles e seu nível de detalhe, e pode ser ligada, atualizada ou substituída sem afetar as outras.

| # | Camada | O que fornece | Principais fontes públicas |
|---|---|---|---|
| 0 | Geodésia | Elipsoide, sistemas de coordenadas (geodésico, ECEF, ENU), tratamento de precisão | WGS84, geoide EGM2008 |
| 1 | Relevo | Elevação do terreno | Copernicus DEM GLO-30, NASADEM / SRTM, ALOS AW3D30 |
| 2 | Batimetria | Fundo de oceanos e lagos | GEBCO, NOAA ETOPO 2022, EMODnet |
| 3 | Imagens | Cor e textura da superfície | Sentinel-2, Landsat 8/9, NASA Blue Marble, NAIP (EUA) |
| 4 | Cobertura do solo e materiais | Do que o chão é feito (rocha, areia, grama, neve, área urbana), para guiar o detalhe procedural | ESA WorldCover 10 m, Copernicus Land Cover |
| 5 | Hidrografia | Rios, lagos, linhas costeiras | HydroSHEDS, OpenStreetMap (água) |
| 6 | Vegetação | Florestas, altura do dossel, distribuição de espécies | Mapas globais de altura do dossel (ETH, Meta/WRI), WorldCover |
| 7 | Edificações e infraestrutura | Prédios, ruas, trilhos, pontes, portos, aeroportos | OpenStreetMap, Overture Maps, footprints abertos da Microsoft e do Google |
| 8 | Oceano | Ondas, correntes, temperatura da superfície do mar | NOAA WaveWatch III, Copernicus Marine Service |
| 9 | Atmosfera e clima | Céu, nuvens, vento, chuva, neblina | NOAA GFS, ECMWF Open Data, ERA5, imagens GOES / Himawari |
| 10 | Noite e céu | Luzes das cidades, sol, lua e estrelas | NASA Black Marble (VIIRS), efemérides do JPL, Hipparcos / Gaia |

Camadas superiores dependem das inferiores (prédios ficam sobre o relevo, ondas ficam sobre a água que conhece a batimetria), nunca o contrário.

## Streaming Guiado pela Visualização

Carregar o planeta inteiro é impossível, então o sistema carrega apenas o que o usuário vê, no nível de detalhe que ele consegue perceber.

1. **Tiles hierárquicos.** Cada camada é dividida em uma quadtree de tiles sobre o globo. Tiles grossos cobrem continentes, tiles finos cobrem poucos metros.
2. **Erro em espaço de tela.** Um tile só é refinado quando seu erro geométrico, projetado na tela, passa de um limite em pixels. Áreas distantes ficam simplificadas, áreas próximas recebem detalhe total.
3. **Descarte (culling).** Tiles fora do campo de visão ou abaixo do horizonte nunca são requisitados.
4. **Pré-visualização primeiro, refinamento depois.** Uma versão em baixa resolução de cada área aparece imediatamente e é substituída progressivamente por dados de maior resolução, para que o usuário nunca veja um mundo vazio.
5. **Pré-carregamento preditivo.** Velocidade, direção e modo de transporte da câmera são usados para requisitar tiles à frente do usuário (um jato precisa de uma antecipação ampla e grosseira; um mergulhador, de uma estreita e detalhada).
6. **Cache em vários níveis.** Memória da GPU, RAM (LRU), armazenamento local persistente e CDN.

### Formatos em avaliação

| Finalidade | Formato |
|---|---|
| Streaming de tiles 3D | OGC 3D Tiles 1.1 (implicit tiling) |
| Malhas de relevo | quantized-mesh, glTF |
| Rasters (elevação, imagens) | Cloud Optimized GeoTIFF (COG), PMTiles |
| Texturas para GPU | KTX2 / Basis Universal |
| Compressão de malhas | Draco, meshoptimizer |

## Precisão em Escala Planetária

Um float de 32 bits não consegue posicionar um objeto com precisão de centímetros a 6.000 km da origem. O motor resolve isso com:

- Coordenadas de 64 bits na CPU para todas as posições do mundo.
- Renderização relativa à câmera (floating origin) na GPU.
- Depth buffer logarítmico ou invertido, para renderizar de 10 cm a 40.000 km no mesmo frame.

## Pipeline de Realismo

- Materiais baseados em física guiados pelas classes de cobertura do solo.
- Texturas procedurais de detalhe mescladas às imagens de satélite em visões próximas, onde a resolução do satélite acaba.
- Espalhamento atmosférico pré-calculado (Rayleigh e Mie) para um céu correto em qualquer altitude e horário.
- Nuvens volumétricas alimentadas por dados reais de cobertura de nuvens e modelos meteorológicos.
- Superfície do oceano via FFT guiada por dados de ondas, com espuma, refração e cáusticas.
- Posições reais do sol e da lua para qualquer data e hora.

## Integração MCP (planejada)

O planeta vai expor um servidor Model Context Protocol (MCP) para que agentes de IA e ferramentas possam interagir com ele:

- Consultar qualquer coordenada: elevação, profundidade, cobertura do solo, clima atual, vento.
- Mover a câmera ou um veículo para um lugar ou ao longo de uma rota.
- Disparar a ingestão e a atualização de camadas específicas.

## Licenciamento e Atribuição dos Dados

Cada base de dados tem sua própria licença. Algumas exigem atribuição, outras exigem compartilhamento pela mesma licença (OpenStreetMap, ODbL) e outras restringem uso comercial (alguns mosaicos de satélite sem nuvens). Cada camada vai declarar suas fontes, e a aplicação vai exibir na tela as atribuições exigidas pelos dados em uso.

## Roadmap

| Fase | Objetivo |
|---|---|
| 1 | Globo: elipsoide real dentro do sistema solar, relevo dos continentes e do fundo do mar, coordenadas geográficas, zoom e câmera livre |
| 2 | Física e personagem: colisões, gravidade, caminhada e câmera de acompanhamento |
| 3 | Primeira região geográfica: área piloto caminhável na Região Metropolitana do Recife, com ruas e edificações reais |
| 4 | Streaming local: deslocamento contínuo entre células, com carregamento preditivo, cache e nível de detalhe |
| 5 | Enriquecimento de cidade: edificações geradas substituídas por modelos próprios, mantendo a identidade geográfica |
| 6 | Escala planetária e gameplay: ruas, edificações e vegetação no mundo todo, imagens de satélite, superfície da água, mergulho e embarcações, atmosfera, ciclo dia e noite, sol e lua, veículos terrestres e aeronaves com física, clima, vento e nuvens em tempo real, tráfego e personagens, servidor MCP |

Esta ordem prevalece sobre a da seção 9 do [documento de visão](./docs/world-engine-technical-vision.md).

## Stack Técnica

Stack candidata, não definitiva. Cada escolha será confirmada por testes de desempenho, compatibilidade e licença.

| Área | Candidata |
|---|---|
| Linguagem principal | Rust (Python apenas onde as bibliotecas geoespaciais justificarem) |
| Gráficos | wgpu, com Vulkan quando necessário |
| Entidades | Bevy ECS ou próprio |
| Física | Rapier 3D |
| Paralelismo e I/O | Rayon, Tokio |
| Processamento geoespacial | GDAL, PROJ |
| Banco geográfico | PostgreSQL + PostGIS |
| Modelos 3D | glTF / GLB, Blender |
| Armazenamento de objetos | S3 compatível ou MinIO |

Lista completa e justificativas na seção 5 do [documento de visão](./docs/world-engine-technical-vision.md).

## Contribuindo

Ideias sobre fontes de dados, técnicas de renderização e arquitetura são bem-vindas via issues.

## Licença

A definir.
