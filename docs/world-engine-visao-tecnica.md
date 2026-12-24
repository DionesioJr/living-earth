# World Engine: Visão e Alinhamento Técnico

**Documento de visão técnica**  
**Data:** 24 de dezembro de 2026  
**Status:** Direção inicial do projeto

## 1. Visão do projeto

Construir uma **World Engine** capaz de representar o planeta Terra inteiro como um mundo digital explorável e jogável.

A experiência desejada é próxima de um GTA de mundo aberto, mas com uma diferença fundamental: o cenário não será um mapa fictício. Ele será baseado no mundo real, usando dados geográficos públicos e fontes licenciadas para gerar automaticamente uma representação inicial de qualquer região do planeta.

A partir dessa base, cidades e regiões poderão ser enriquecidas progressivamente até alcançar alto nível de fidelidade visual e de interação. O jogador deverá poder escolher uma localização, caminhar por ela e, conforme a região evoluir, interagir com edifícios, veículos, pessoas e atividades do ambiente.

**Objetivo de longo prazo:** um mundo planetário contínuo, com exploração livre, streaming geográfico e cidades aprimoradas de forma independente.

## 2. Princípios e decisões de alinhamento

1. **Escala planetária desde a arquitetura:** o sistema deve representar o planeta inteiro, mesmo que o desenvolvimento e a validação comecem por uma pequena região.
2. **Realismo progressivo:** todas as regiões devem ter uma representação inicial; regiões selecionadas podem receber ativos próprios e maior detalhamento.
3. **Dados geográficos independentes da engine:** coordenadas, geometrias, identificadores, metadados e catálogo de ativos devem existir fora do runtime gráfico.
4. **Engine própria como direção tecnológica:** Rust será a linguagem central para construir o núcleo e os subsistemas próprios.
5. **Desempenho como requisito de arquitetura:** renderização em tempo real, carregamento assíncrono, pré-carregamento, LOD e descarregamento precisam ser planejados desde o início.
6. **Mundo jogável, não apenas visualização:** ruas, terreno, edifícios e objetos precisam evoluir para suportar colisões, movimentação e interação.
7. **Fontes e licenças rastreáveis:** cada conjunto de dados e ativo deve ter origem, licença, atribuição e condições de uso registradas.
8. **Evolução por substituição:** um edifício procedural deve poder ser substituído por um modelo detalhado sem perder sua identidade geográfica ou suas relações com o mundo.

## 3. O que o projeto pretende construir

O produto não é apenas um jogo nem apenas um visualizador de mapas. É uma infraestrutura própria para transformar dados do mundo real em ambientes tridimensionais jogáveis.

### 3.1 Planetary Core

Responsável pela representação espacial global:

- Sistema de coordenadas geográficas e conversões para coordenadas locais.
- Hierarquia espacial do planeta em regiões, células, tiles e objetos.
- Identidade persistente para ruas, edifícios, quadras e pontos de interesse.
- Consultas espaciais, vizinhança e relações topológicas.
- Precisão numérica em escala planetária e local.

### 3.2 Geospatial Ingestion

Responsável por adquirir, interpretar, normalizar e versionar dados:

- Importação de ruas, avenidas, quadras e edifícios.
- Importação de relevo, hidrografia, cobertura do solo e vegetação.
- Normalização de fontes com diferentes formatos, resoluções e sistemas de coordenadas.
- Validação de geometria e consistência topológica.
- Registro de proveniência, licença, data de captura e versão dos dados.

### 3.3 World Generator

Responsável por transformar dados geográficos em uma representação 3D:

- Geração de malha viária e calçadas.
- Geração de quadras e volumes básicos de edifícios.
- Estimativa ou uso de alturas quando houver dados confiáveis.
- Geração procedural de elementos urbanos e vegetação.
- Criação de colisões e estruturas simplificadas para gameplay.
- Exportação de ativos em formatos adequados ao runtime.

### 3.4 World Streaming Engine

Responsável por manter o mundo carregado conforme a posição, velocidade e direção do jogador:

- Divisão espacial em células e níveis hierárquicos.
- Carregamento assíncrono e priorizado.
- Pré-carregamento com base na direção e velocidade de deslocamento.
- Cache de dados e ativos.
- LOD de geometria, textura, animação e simulação.
- Descarregamento de regiões distantes.
- Controle de memória de CPU e GPU.
- Transições sem interrupções perceptíveis.

### 3.5 Reality Enrichment Engine

Responsável pela evolução do cenário genérico para o cenário de alta fidelidade:

- Editor para selecionar regiões, quadras e edifícios.
- Associação entre objetos geográficos e ativos 3D próprios.
- Substituição de volumes procedurais por modelos detalhados.
- Variações de fachadas, materiais, interiores e mobiliário urbano.
- Versionamento, revisão e publicação de ativos.
- Preservação de coordenadas, identidade e conexões com ruas e objetos vizinhos.

### 3.6 Runtime de jogo e simulação

Responsável pela experiência jogável:

- Câmera em primeira e terceira pessoa.
- Personagem, animação e movimentação.
- Física, colisões, veículos e interação.
- NPCs, pedestres e tráfego.
- Clima, iluminação e ciclo de tempo.
- Áudio espacial.
- Futuramente: economia, missões, inventário, reputação e sistemas de RPG.
- Futuramente: multiplayer e persistência compartilhada, se fizerem parte do escopo.

## 4. Estratégia de representação do planeta

O planeta não deve ser carregado como um único cenário convencional. A representação global deve funcionar como uma estrutura espacial hierárquica, enquanto a experiência detalhada é carregada localmente.

### 4.1 Níveis de enriquecimento

| Nível | Conteúdo |
|---|---|
| 0: Geográfico | Terreno, relevo e referências de localização |
| 1: Urbano básico | Ruas, quadras e volumes simples de edifícios |
| 2: Estruturado | Alturas, tipos de construção, calçadas e elementos urbanos |
| 3: Detalhado | Fachadas, materiais, vegetação e mobiliário urbano |
| 4: Premium jogável | Interiores selecionados, colisões refinadas, objetos interativos e simulação local |

A disponibilidade de cada nível deve ser registrada por região e por objeto. Uma região não enriquecida continua explorável com a representação disponível, sem exigir que todo o planeta esteja no nível máximo.

### 4.2 Identidade dos objetos

Cada objeto geográfico deve possuir uma identidade estável no sistema, independente do arquivo ou modelo que o representa.

Exemplos de entidades:

- Planeta, região e célula espacial.
- Cidade, bairro e quadra.
- Segmento de rua e interseção.
- Edifício e unidade interna, quando aplicável.
- Terreno, corpo d'água, vegetação e ponto de interesse.
- Ativo 3D e versão do ativo.

A identidade permite atualizar a fonte geográfica, trocar um modelo procedural por um modelo próprio e manter referências entre sistemas.

## 5. Stack tecnológica proposta

A escolha inicial prioriza Rust e componentes que possam ser substituídos conforme os testes revelarem necessidades reais.

| Área | Tecnologia / formato | Papel |
|---|---|---|
| Linguagem principal | Rust | Núcleo, ferramentas e subsistemas de runtime |
| Gráficos | wgpu; Vulkan quando necessário | Abstração gráfica e acesso à GPU |
| ECS | Bevy ECS ou ECS próprio | Organização de entidades e sistemas |
| Engine de referência | Bevy | Prototipagem e possível reaproveitamento de componentes |
| Física | Rapier 3D | Corpos rígidos, colisões, sensores e juntas |
| Paralelismo | Rayon | Processamento paralelo de dados |
| Assíncrono e I/O | Tokio | Tarefas assíncronas, rede e operações de I/O |
| Dados geográficos | OpenStreetMap e outras fontes licenciadas | Ruas, edifícios e pontos de interesse |
| Processamento geoespacial | GDAL, PROJ e bibliotecas Rust compatíveis | Conversão, reprojeção e processamento de dados |
| Banco geográfico | PostgreSQL + PostGIS | Metadados, geometrias e consultas espaciais |
| Dados raster | GeoTIFF, COG e formatos adequados à fonte | Elevação e imagens geográficas |
| Streaming 3D | 3D Tiles, sujeito à avaliação do pipeline | Distribuição hierárquica de conteúdo 3D |
| Modelos 3D | glTF / GLB | Intercâmbio e distribuição de modelos |
| Modelagem | Blender | Criação e preparação de ativos |
| Procedural avançado | Houdini, opcional | Geração e preparação de conteúdo |
| Armazenamento de objetos | S3 compatível ou MinIO | Tiles, modelos, texturas e pacotes |
| API administrativa | NestJS, opcional | Administração, catálogo e operações de backoffice |
| Ferramentas de ingestão | Rust e Python quando ecossistema geoespacial justificar | Importação e processamento em lote |

**Importante:** essa tabela é uma stack candidata, não uma decisão irreversível. Bibliotecas e frameworks devem ser avaliados por testes de desempenho, compatibilidade, licença, maturidade e custo de manutenção.

### 5.1 Rust como base

Rust é a linguagem principal pretendida para:

- Núcleo geográfico e espacial.
- Sistema de entidades e componentes, se adotado.
- Gerenciamento de memória e recursos.
- Streaming e cache de ativos.
- Processamento paralelo.
- Pipeline de geração procedural.
- Comunicação entre subsistemas.
- Ferramentas de ingestão e validação.

Python pode ser usado pontualmente quando bibliotecas geoespaciais maduras reduzirem significativamente o esforço. Isso não altera a direção de manter o núcleo de produção em Rust.

### 5.2 Bevy: aproveitar ou não?

Bevy merece uma avaliação prática porque oferece um ecossistema de engine em Rust, ECS e integração gráfica. Porém, não se deve presumir que ele já resolva a escala planetária, o streaming e a fidelidade visual desejados.

A decisão deve vir de um protótipo comparando:

- Usar Bevy como base do runtime.
- Usar Bevy ECS e componentes selecionados com um runtime próprio.
- Construir um runtime especializado com wgpu.

A arquitetura deve evitar dependência desnecessária de APIs específicas de uma engine.

## 6. Requisitos de desempenho

O jogo precisa manter a renderização responsiva enquanto executa streaming, física, animação, áudio e simulação.

### 6.1 Metas iniciais de frame time

| Taxa | Orçamento total por quadro |
|---|---:|
| 30 FPS | 33,3 ms |
| 60 FPS | 16,7 ms |
| 120 FPS | 8,3 ms |

A primeira meta de validação deve ser 60 FPS em uma configuração de hardware definida. A meta de 120 FPS deve ser avaliada posteriormente em hardware compatível.

Não basta medir a média. É necessário observar p95 e p99 do tempo de quadro, travamentos, uso de memória, tempo de carregamento e estabilidade durante deslocamento rápido.

### 6.2 Estratégia de streaming

O sistema deve trabalhar com pelo menos três estados de região:

- **Ativa:** conteúdo próximo, com geometria, colisões e simulação necessárias ao gameplay.
- **Pré-carregada:** conteúdo previsto para entrar na área ativa, preparado em segundo plano.
- **Distante:** somente metadados e representação de baixo custo, ou conteúdo descarregado.

O pré-carregamento deve considerar velocidade, direção, campo de visão, conectividade das ruas e orçamento de memória. Download, leitura, descompressão, criação de recursos de GPU e preparação de colisões não devem bloquear a thread de renderização.

## 7. Fontes de dados e licenciamento

A base inicial poderá combinar:

- OpenStreetMap para ruas, edifícios, quadras e pontos de interesse, conforme cobertura e tags disponíveis.
- Modelos digitais de elevação e dados de terreno de fontes públicas, respeitando resolução e licença.
- Dados hidrográficos e de cobertura do solo.
- Imagens de satélite ou aéreas de provedores com licença compatível com o uso pretendido.
- Levantamentos, fotografias e modelos produzidos pela equipe ou por parceiros autorizados.

### 7.1 Google Street View e imagens de terceiros

Street View pode servir como referência visual dentro dos limites dos termos aplicáveis. Não se deve assumir que imagens podem ser baixadas, armazenadas, transformadas em texturas ou usadas para reconstruir modelos 3D.

Antes de integrar qualquer fonte, verificar expressamente:

- Permissão para uso comercial em jogo.
- Permissão para armazenamento e redistribuição.
- Permissão para gerar obras derivadas ou modelos 3D.
- Regras de atribuição.
- Restrições de cache, extração e treinamento.
- Cobertura territorial, resolução e atualização.

O sistema deve registrar a licença e a origem de cada dado e ativo. O uso de OSM também exige atenção à ODbL, atribuição e possíveis obrigações relativas a bases derivadas.

## 8. Arquitetura lógica inicial

```text
world-engine/
├── runtime/
│   ├── renderer/
│   ├── world-runtime/
│   ├── physics/
│   ├── camera/
│   ├── entity-system/
│   └── audio/
│
├── world-core/
│   ├── coordinates/
│   ├── spatial-index/
│   ├── world-schema/
│   ├── identity/
│   └── topology/
│
├── pipelines/
│   ├── ingestion/
│   ├── normalization/
│   ├── validation/
│   ├── procedural-generation/
│   ├── asset-cooking/
│   └── publishing/
│
├── streaming/
│   ├── scheduler/
│   ├── cache/
│   ├── lod/
│   ├── region-manager/
│   └── asset-loader/
│
├── enrichment/
│   ├── asset-registry/
│   ├── city-editor/
│   ├── replacement/
│   └── versioning/
│
├── simulation/
│   ├── traffic/
│   ├── pedestrians/
│   ├── weather/
│   └── world-state/
│
├── services/
│   └── administration-api/
│
└── infrastructure/
    ├── postgis/
    ├── object-storage/
    └── observability/
```

Essa é uma organização conceitual. A divisão em crates e processos deve ser feita conforme as fronteiras reais de responsabilidade, evitando fragmentação prematura.

## 9. Plano de desenvolvimento

### Fase 1: Prova do runtime 3D

Objetivo: provar que a base técnica em Rust consegue renderizar uma cena 3D interativa.

Entregáveis:

- Janela e loop de renderização.
- wgpu inicializado.
- Câmera livre e câmera em terceira pessoa.
- Malha, textura e material.
- Input e movimentação básica.
- Métricas de frame time.

**Critério de saída:** cena interativa estável, com medição de desempenho.

### Fase 2: Física e personagem

Objetivo: permitir que um personagem caminhe em um cenário 3D.

Entregáveis:

- Integração do Rapier ou alternativa validada.
- Colisões e corpo do personagem.
- Gravidade e movimentação.
- Câmera de acompanhamento.
- Testes de estabilidade física.

**Critério de saída:** movimentação consistente em uma cena com colisões.

### Fase 3: Primeira região geográfica

Objetivo: transformar dados reais de uma pequena área em cenário caminhável.

Entregáveis:

- Seleção de uma área piloto na Região Metropolitana do Recife.
- Importação de ruas e edifícios do OSM.
- Conversão de coordenadas geográficas para coordenadas locais.
- Geração de ruas, quadras e volumes de edifícios.
- Terreno e colisões.
- Registro de origem e licença dos dados.

**Critério de saída:** personagem consegue caminhar por uma área real gerada a partir de dados geográficos.

### Fase 4: Streaming local

Objetivo: deslocar-se por uma região maior sem carregar tudo simultaneamente.

Entregáveis:

- Divisão em células.
- Scheduler de carregamento.
- Pré-carregamento por direção e velocidade.
- Cache e descarregamento.
- LOD de geometria.
- Métricas de memória e travamentos.

**Critério de saída:** deslocamento contínuo entre células sem bloqueios perceptíveis, dentro do orçamento de hardware definido.

### Fase 5: Enriquecimento de cidade

Objetivo: substituir conteúdo procedural por ativos próprios.

Entregáveis:

- Identidade persistente de edifícios e objetos.
- Catálogo de ativos.
- Ferramenta inicial de associação de modelo a objeto geográfico.
- Versionamento e publicação.
- Substituição sem deslocamento de ruas ou perda de relações espaciais.

**Critério de saída:** uma quadra procedural pode ser enriquecida com modelos próprios mantendo alinhamento geográfico.

### Fase 6: Escala planetária e gameplay

Objetivo: expandir a hierarquia espacial e adicionar sistemas de jogo.

Entregáveis progressivos:

- Navegação global entre regiões.
- Streaming em múltiplas escalas.
- Representações de baixo custo para regiões distantes.
- Veículos e tráfego.
- NPCs e pedestres.
- Interações, missões e sistemas de RPG.
- Multiplayer, caso priorizado.

**Critério de saída:** definido por testes de escala, desempenho, cobertura de dados e experiência de jogo.

## 10. Primeiro MVP: o que precisa ser provado

O primeiro MVP não é um GTA completo nem o planeta inteiro em alta definição. É uma prova integrada da fundação tecnológica.

1. Renderizar uma cena 3D em Rust.
2. Controlar um personagem com câmera.
3. Aplicar física e colisões.
4. Importar dados reais de uma pequena região.
5. Gerar ruas e volumes de edifícios.
6. Permitir caminhar pelo cenário.
7. Dividir a região em células e carregá-las sob demanda.
8. Substituir ao menos um edifício procedural por um modelo próprio.

**Resultado esperado:** uma pequena área real, jogável e expansível, demonstrando que o pipeline geográfico, o runtime e o streaming funcionam juntos.

## 11. Riscos técnicos que precisam ser tratados

- **Escala planetária:** coordenadas globais e precisão local exigem uma estratégia robusta, como origem local móvel ou sistemas de coordenadas hierárquicos.
- **Streaming:** carregamento de arquivos não é suficiente; recursos de GPU, colisões e simulação também precisam de ciclo de vida próprio.
- **Dados incompletos:** OSM e outras fontes variam muito em cobertura, precisão e atributos.
- **Realismo:** geometria correta não garante aparência realista; materiais, iluminação, fachadas, vegetação e detalhes são determinantes.
- **Física:** o mundo pode ter escala global, mas a simulação física deve operar em espaços locais controlados.
- **Conteúdo:** modelar cada cidade em alto detalhe é um esforço de produção contínuo; ferramentas de edição e substituição são essenciais.
- **Licenciamento:** dados, imagens, modelos e ferramentas precisam ter uso compatível com distribuição comercial.
- **Escopo:** construir renderer, física, streaming planetário, simulação e conteúdo ao mesmo tempo aumenta muito o risco. As fases devem ter critérios objetivos de saída.

## 12. Direção final

A direção proposta é construir uma **engine planetária própria, com Rust como linguagem central**, focada em transformar dados geográficos do mundo real em ambientes 3D jogáveis.

O projeto deve manter separadas:

- A representação geográfica e a identidade dos objetos.
- A geração e o enriquecimento do conteúdo.
- O streaming e o gerenciamento de recursos.
- O runtime de renderização, física e gameplay.
- As ferramentas de produção e administração.

A prioridade imediata é validar o runtime 3D em Rust e, em seguida, integrá-lo a uma pequena região real da Região Metropolitana do Recife. A escala planetária é o objetivo arquitetural; o desenvolvimento deve avançar por provas técnicas pequenas, mensuráveis e integradas.

**Princípio central:** não começar construindo um GTA inteiro. Começar construindo a infraestrutura capaz de transformar qualquer região do planeta em um mundo jogável e progressivamente ultrarrealista.
