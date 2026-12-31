# Changelog

## Regras deste arquivo
- Máximo de 300 linhas. Entrada mais nova no topo, uma seção por data (`## DD/MM/AAAA`), sem data repetida.
- Até 14 dias: detalhado. O que mudou, por que e o componente-chave, em até 3 frases por item.
- De 15 dias a 2 meses: uma linha por item, só o que mudou. Itens pequenos do mesmo dia se juntam numa linha.
- Mais de 2 meses: uma seção por mês (`## MM/AAAA`) com até 5 linhas de marcos.
- A cada entrada nova, rebaixe o que mudou de faixa. Passou de 300 linhas: condense primeiro a faixa mais antiga.
- Nada de narrativa de depuração, lista de testes ou prova ao vivo: isso vai no commit.
- O que ainda não tem commit fica só na seção "Sem commit, com status", no topo, e desce para a data quando o commit for feito. A lista completa do que falta fica em [`backlog.md`](./backlog.md).

## Sem commit, com status
Atualizado em 27/12/2026, 15h. Detalhes em [`backlog.md`](./backlog.md).

**Em andamento**
- 24 FPS no Máximo.

**Próximo**
1. Detalhe completo no resto do mundo, que depende de espaço em disco.

## 31/12/2026
- **Conferência de cidades mede altura de verdade:** `check_city.py` separava os prédios com altura medida dos só estimados pelo `building_heights`, somando os dois no mesmo contador. O limiar `least_known_height` do assunto `buildings` agora olha só a fração medida, e a linha impressa mostra as duas frações separadas (`height_shares`). Backlog 108, parte 1 de 2.

## 28/12/2026
- **Muros do Recife de volta:** 253 blocos do centro estavam sem muros e quintais desde a retirada dos prédios sobrepostos, porque a lista apontava para a numeração antiga. 774 mil religados, e `check_city.py` agora detecta o caso.
- **Botão "Céu limpo" (Z)** na tela, que esconde as nuvens e depois as devolve na qualidade de antes (`viewer/settings_view.rs`).
- **Caminhos do mundo inteiro:** 20,6 milhões de km de estradas de terra, 8,7 de vias de serviço, 5,5 de trilhas, 2,7 de calçadas e 0,5 de ciclovias (Overture e OpenStreetMap, `streets/global/minor.py`), em 2,6 GB. Conferido em Paris, Kyoto, Quênia e Alpes.

## 27/12/2026
- **Velocidade no Máximo, segunda etapa, com a mesma imagem:** no Marco Zero, parado, o quadro leva cerca de metade do tempo. Árvores distantes vizinhas vão à placa em um comando só (`vegetation/draw.rs`), e a resposta sobre o que está escondido é reaproveitada com a câmera parada (`visibility/hidden.rs`). As paredes maciças têm a profundidade calculada antes da pintura, para não pintar o que está tapado (`layers/buildings.rs`, `cells/facing.rs`).
- **Perfil "Máximo leve"** para computador fraco: tudo o que o Máximo mostra, com a cena em 77% e ampliada. O Máximo não muda, e um teste impede que seja reduzido (`settings.rs`).
- **Ruas do mapa inteiro:** a metade direita da pista aparecia coberta de areia e mato, porque o desenho lia largura zero no meio da rua. Corrigido na ligação dos triângulos (`streets/extrude.rs`), com teste.
- **Rio de Janeiro completo** nos 15 assuntos: 2,3 milhões de prédios, 1,3 milhão com altura medida pelo município, relevo, telhados, chão e areia com cor real, centro e zona sul em detalhe (`city_details/rio_de_janeiro.py`).
- **Aracaju criada** com os 15 assuntos: 250 mil prédios, relevo, telhados, chão e areia com cor real, praças do centro e a catedral (`city_details/aracaju.py`).
- **João Pessoa completa** nos 15 assuntos: 326 mil prédios, relevo, telhados, chão e areia com cor real, trens, muros e o centro histórico (`city_details/joao_pessoa.py`).
- **Dados num lugar só:** o atalho lia pastas provisórias em que faltavam Rio de Janeiro e Fernando de Noronha. Agora lê só `data/regions`.
- **Ruas vistas de cima:** fora das cidades detalhadas, as ruas de bairro sumiam a mais de 4 km e as avenidas viravam zigue-zague. Agora aparecem todas até cerca de 20 km da câmera, com o traçado preciso e a sombra das nuvens (`world_roads/town.rs`). Só carrega acima de 690 m de altura.
- **Caminhos do Brasil:** 1,0 milhão de km de estradas de terra, 309 mil de vias de serviço, 133 mil de trilhas, 43 mil de calçadas e 9 mil de ciclovias, com o piso quando a fonte informa (Overture e OpenStreetMap, `streets/global/minor.py`, `world_streets.rs`). `audit.py` lista as cidades com poucas ruas.
- **Cidades do interior:** Bonito, Caruaru, Afogados da Ingazeira e São José do Egito geradas por um comando (`pipelines/new_city.py`), com relevo, prédios, ruas, árvores, telhados e lugares. Parte das alturas e do piso das ruas é estimada.
- **Centro de Bonito** com matriz, capela, prefeitura, praça e teleférico (`towers.rs`, `rope_way.rs`, `terraces.rs`), e **Nova Cruz II** com piso, calçada, postes e 7 fachadas (`nova_cruz.py`).
- **O mundo inteiro:** estradas das rodovias às ruas de bairro, 2 milhões de semáforos e 13,8 milhões de faixas de pedestre (Overture e OpenStreetMap, `world_streets.rs`, `world_roads.rs`), rios e lagos (OpenStreetMap pelo Protomaps, `water_layer/atlas.rs`) e 5,7 milhões de lugares na busca (GeoNames, `search/shards.rs`).
- **Velocidade no Máximo, sem cortar nada:** no Marco Zero, parado, o quadro caiu de 392 para cerca de 145 ms. O programa parou de consultar o disco a cada quadro (`tile_stream.rs`), desenha os prédios antes do chão e do mais perto para o mais longe, e pula o que a placa diz estar escondido (`visibility/hidden.rs`). A lista de plantas é guardada enquanto a câmera quase não muda (`vegetation/steady.rs`), e o reflexo só é calculado onde há água visível.
- **Cronômetro por etapa** do quadro, ligado com `EARTH_STATS` na medição (`pass_times.rs`).
- **Nuvens** com volume, detalhe fino e luz espalhada no miolo, sem granulado (`clouds_*.wgsl`).
- **Fozes:** o rio passa ao mar aos poucos, sem faixa de areia, em todo o litoral (`water_layer/mouths.rs`). O fundo raso fica abaixo da maré, e a cor real da água cobre até Maria Farinha. `check_mouths.py` confere as fozes sozinho.
- **Prédios** apoiados na altura do piso da cidade (`raised_ground.rs`), contornos sobrepostos separados (`pipelines/buildings/separate.py`) e cornijas que param no vizinho.
- **Marco Zero:** Armazéns do Porto, guarda do cais, bancos, tocos, placa, cestos, faixa de pedestres e base da torre redonda, comparados com o Street View. Segunda rodada: refletores à noite, interior e vidro dos armazéns, faixa gasta, manchas e sujeira no piso, letreiro legível e grelhas do cais.
- **Ruas:** largura, calçamento e obstáculos corrigidos com o cadastro da Prefeitura (`pipelines/streets/refine.py`).

## 26/12/2026
- Folhas contra o Sol baixo não brilham mais do que a luz que recebem (`vegetation_light.wgsl`).
- Dia continua dia debaixo de uma nuvem, e à noite os postes e refletores iluminam o piso, as fachadas e as árvores em volta, com as fachadas históricas do centro acesas de baixo (`layers/lamps.rs`, `globals.wgsl`, `shadow_receive.wgsl`).
- O piso e o mobiliário das ruas montam de 3 a 7 vezes mais rápido e com metade dos pontos na memória: cada ponto do chão é calculado uma vez, e só os trechos de cais próximos são consultados (`city_details/builder.rs`, `quay_reach.rs`).
- Marco Zero e Parque das Esculturas como no real: estátua de Naná Vasconcelos, coluna e peças de Brennand, cerca com aves, estrada e pedras do molhe, faixa gravada, azulejos e bancos. A Rosa dos Ventos ficou rente ao piso (`city_details/props/`, `pipelines/city_details/marco*.py`). Dados em `data/staging/city`.
- Coqueiro novo no mapa inteiro, com folíolos, tronco com anéis e folhas secas, e troca de detalhe das árvores sem pontilhado (`layers/vegetation/palm.rs`).
- Lotes das casas no Recife inteiro: muros, cercas, portões, piso de quintal e terrenos baldios por tipo de bairro, com 14 mil trechos reais do OpenStreetMap, escada ou rampa nas portas e base de pedra. O muro bloqueia quem caminha (`mesh/lot.rs`, `house/steps.rs`, `pipelines/lots`).
- Estradas suaves: cada rua tem um perfil de subida e descida contínuo, os encontros ficam na mesma altura, a calçada tem meio-fio e o terreno acompanha a borda. A pessoa caminhando usa a mesma altura (`streets/road.rs`, `terrain/grading.rs`, `pipelines/streets/profile.py`).
- Luz natural: Sol, céu e Lua iluminam tudo a partir da mesma atmosfera, com a hora e o lugar reais, no lugar de uma cor fixa por superfície. A claridade se adapta como o olho, e a névoa engrossa com a distância e perto do chão (`layers/sky/light.rs`, `table.rs`, `globals.wgsl`).
- A maré alta não cobre mais o chão ao lado do cais: a altura do cais vale também nos blocos vizinhos do mapa, e não só naquele onde o trecho começa (`city_details/mesh.rs`, `pipelines/city_details/quay_levels.py`).
- O relevo das fachadas e o mar completo só são preparados quando estão ligados nas configurações, para abrir mais rápido no modo leve (`startup/extras.rs`, `water/complete.rs`).
- O mapa abre na hora, com tela de carregamento, e a janela responde enquanto terreno, ruas e prédios são preparados em paralelo. Sombras, nuvens e plantas chegam depois, e o que está desligado não é preparado (`startup/`, `window/loading.rs`).
- Checagem automática das 20.542 ruas num raio de 20 km do Marco Zero, com dados do OpenStreetMap e da Prefeitura: nota, problemas e lacunas de cada rua em `street_checklist.csv` (`pipelines/streets/audit.py`).
- Pisos no tamanho de verdade: as peças da praça, os blocos e os paralelepípedos tinham cerca do dobro do tamanho e pareciam enormes na visão da pessoa (`city_details_surface.wgsl`, `street_floor.wgsl`).
- Água do Recife: reflete prédios, cais, céu e luzes, tem a cor medida por satélite (Sentinel-2), ondas com relevo perto da câmera, porto calmo atrás dos quebra-mares e espuma no arrecife. Reflexo, relevo e espuma só no nível Completo (`layers/water`, `water_reflection.wgsl`, `pipelines/water`).
- As plantas não nascem mais na faixa que a maré cobre, em frente ao cais (`vegetation/habitat.rs`).
- Limite de estilos de fachada de 64 para 128 (`buildings/style.rs`).
- Carro para dirigir entregue e retirado no mesmo dia, a pedido do usuário. O código fica no commit 388e0cc.
- Só é desenhado o que aparece na câmera: prédios, ruas, mobiliário e trilhos divididos em células de 150 m. O carregamento começa pelo que se vê, do perto ao longe, depois os lados e por último atrás (`cells.rs`, `visibility.rs`, `tile_stream/urgency.rs`).
- Rosa dos Ventos do Marco Zero refeita sobre fotos livres vistas de cima: quatro braços diferentes, dois verdes, 11 nomes no anel branco e a placa do Km 0. Junto, o armazém do artesanato com letreiro, 12 casarões da Rua da Aurora e a calçada da Marquês de Olinda (`city_details/rose.rs`, `hall.rs`). Dados em `data/staging/marco_zero`.
- A pessoa caminhando não entra mais no chão: o corpo se apoia no asfalto, nas calçadas e nos pisos, desenhados de 33 a 70 cm acima do relevo (`earth-core::collision::pavement`).
- A sombra das nuvens desliza com o vento. Antes ficava parada 4 segundos e pulava, e parecia que as sombras dos prédios se mexiam (`layers/clouds/shadow_pass.rs`).
- O programa não espera mais a placa de vídeo a cada quadro. Um medidor de tempo temporário das nuvens tinha entrado por engano (`renderer.rs`).
- Fachadas, segunda etapa: vidro claro que reflete o céu e os prédios vizinhos, sacadas com plantas, cadeiras, varal e ar-condicionado, persianas visíveis de longe, calhas, beirais e topo dos prédios com caixa d'água e equipamentos (`buildings/relief`, `facade_glass.wgsl`).
- Vegetação, segunda etapa: tapete de plantas até 750 m, arbustos fechados, mais flores, e na colina de teste de 7,9 para 1,4 milhão de triângulos (`ground_plants/carpet.rs`).
- Nuvens, segunda etapa: a quantidade no céu segue a previsão, os topos têm relevo e sombra vistos de cima, as bordas não são mais pontilhadas, e o desenho reaproveita os quadros anteriores para pesar menos (`layers/clouds/history.rs`, `coverage.rs`, `clouds_resolve.wgsl`). A previsão inteira se atualiza com um comando (`pipelines/weather/update.py`).
- Câmera da pessoa caminhando, com botão "Caminhar" e a tecla Enter: altura dos olhos, balanço do passo, corrida a 16 km/h, e o ponto de partida é o chão livre mais perto, não o telhado (`walker.rs`, `camera/modes.rs`, `viewer/settings_view.rs`).
- Trilhos antigos do Bairro do Recife só aparecem embutidos no piso. O metrô desenhava os mesmos trilhos de novo, com dormentes e pedra por cima da praça (`pipelines/railways/sources.py`, `build.py`).
- O mouse vira a visão no voo livre, no chão e no helicóptero: clicar ou andar com W A S D prende o ponteiro, e Esc solta. Arrastar continua movendo o mapa no voo livre (`window/look.rs`, `viewer/navigation.rs`).
- Piso de cada rua pelo OpenStreetMap: asfalto, concreto, paralelepípedo, bloco, terra e cascalho, com ciclofaixas vermelhas e desgaste ilustrativo (remendos, trincas, bueiros, areia). Onde a fonte não informa, continua asfalto ou é estimado pelos vizinhos, com aviso (`streets/surface.rs`, `street_floor.wgsl`, `street_wear.wgsl`).
- Prédios não ficam mais enterrados: o piso se apoia no lado alto do terreno, a base aparece no lado baixo, e 144 morros falsos sob galpões saíram do relevo. Com um lado mais de 1 m abaixo do chão, de 13,3% para 0,5% de 1,2 milhão de prédios (`mesh/footing.rs`, `pipelines/terrain/ground/false_hills.py`).
- Fachadas com profundidade de verdade perto da câmera: janelas recuadas com caixilho, peitoril e sombra, sacadas, grades, portas e brises em 3D, e seis materiais de parede reais (CC0), em todo o mapa. De longe continuam desenhadas, sem troca visível (`buildings/relief`, `layers/near_facades.rs`, `facade_surface.wgsl`). O nível se ajusta no painel.
- Metrô, VLT e trilhos da região: via com dormentes e pedra, catenária, muros, viadutos com pilares e 37 estações com plataforma e cobertura, sem trens. Colisão incluída, e 34 estações na busca (`pipelines/railways`, `earth-core::railways`, `layers/railways.rs`). Alturas, coberturas e 11 plataformas são estimadas, e a tela avisa.
- Ruas do centro corrigidas pela comparação com o Street View: o piso não cobre mais a pista (161 ruas), pedra escura e trilhos do bonde na Rua do Bom Jesus, calçada de pedra portuguesa na Rio Branco e cúpula cinza no Marco Zero (`pipelines/city_details/pavements.py`, `city_details_surface.wgsl`).
- Plantas do chão em 3D: capim alto, arbustos, flores e folhas caídas, 20 tipos, com vento e sombra, que não nascem em rua, prédio, água nem praça (`layers/ground_plants`, `earth-core::vegetation::habitat`). Árvores com copas irregulares, raízes e flores, e afastadas de ruas e praças. A quantidade se ajusta no painel.
- Nuvens com volume em três camadas, com tipo, altura, quantidade e vento da previsão da NOAA de 3 em 3 horas, luz do céu real e sombra no chão e no mar. Antes era uma camada lisa e parada a 1.500 m (`earth-core::weather::clouds`, `layers/clouds`, `pipelines/weather/clouds.py`). O painel tem quatro níveis.
- Postes do Recife inteiro alinhados rua por rua na beira da calçada, com fios, faixas de pedestres, semáforos, paradas, paraciclos, radares e outros objetos, só em posição com fonte (`pipelines/city_details/rows.py`, `lamp_posts.py`, `crossings.py`, `earth-core::city_details`). Os fios são ilustrativos, e a tela avisa.
- Casas da região metropolitana, começando pelo Desterro: altura estimada em 1.225.441 prédios que não tinham (Google Open Buildings 2.5D, CC BY 4.0, erro mediano de 0,73 m) e tipos de casa com muro, portão, telhado de barro ou fibrocimento, tijolo aparente e caixa d'água, com a frente para a rua (`pipelines/building_heights`, `buildings/houses.rs`, `mesh/house.rs`). A tela avisa que a altura é estimada.
- Som ambiente offline, com 12 gravações CC0: mar, água, vento, chuva, pássaros, noite e cidade, conforme o lugar, a altura, a hora e a previsão (`earth-core::soundscape`, `earth-viewer/src/sound`). F7 liga, F8 muda o volume, e a escolha fica salva no painel. Biblioteca de áudio `kira`.
- Painel de configurações (F9, botão ou menu): cinco perfis, do Desempenho ao Máximo realismo, ajuste de cada item e escolhas salvas em `%APPDATA%\Terra\settings.json`. O mapa abre em Qualidade e não reduz nada sozinho; o modo automático virou opção (`settings.rs`, `settings_panel.rs`, `viewer/settings.rs`).
- Novotel Recife Marina com a forma real, de navio inclinado: grade em paralelogramos com 1,9 m de profundidade, térreo aberto sobre pilares, letreiro aceso à noite, cobertura, anexo e píeres. Entrou um descritor de prédios marcantes por partes, que serve para os próximos (`earth-core::remarkable`, `layers/remarkable.rs`, `pipelines/remarkable_buildings`). Várias medidas são estimadas.

## 25/12/2026
- Setas no asfalto só onde o OpenStreetMap informa o movimento de cada faixa (`turn:lanes`). Antes toda rua de mão única ganhava setas que não existem na rua real (`shaders/streets.wgsl`).
- Fábrica da Vitarella, em Jaboatão, com galpões, torre e estacionamentos no lugar das caixas cinzas, e o nome dela e de outras indústrias na busca. Alturas estimadas (`pipelines/city_details/buildings_of_note_jaboatao.py`, `pipelines/landmarks`).
- O FPS aparece mesmo abaixo de 4 quadros por segundo. Antes o número sumia justamente quando o mapa estava mais lento (`window.rs`).
- Novotel Recife Marina, no Cais de Santa Rita, no lugar da caixa cinza de 3 m: arcos no térreo, cinco andares de varandas e pontas brancas. Altura estimada, porque nenhuma fonte publica (`pipelines/city_details/buildings_of_note_recife.py`).
- Praças e parques do Recife inteiro: 594 pisos, caminhos, gramados, espelhos d'água, quadras, parquinhos, academias, grades e a fonte do Entroncamento, só em posição com fonte (`pipelines/city_details/squares.py`, `earth-core::city_details`).
- 3.785 postes, semáforos e paradas do centro saíram do meio da rua para o meio-fio, porque a rua é desenhada com largura estimada (`pipelines/city_details/kerbs.py`).
- Prédios em volta do Marco Zero como são: Caixa Cultural, Associação Comercial, Santander Cultural, Torre Malakoff, Sinagoga e os sobrados da Rua do Bom Jesus, 63 descritos um a um por fotos de licença livre (`buildings/notes.rs`, `buildings/style.rs`, `pipelines/city_details/buildings_of_note.py`). Em zona preservada, a altura não escolhe mais fachada de torre moderna.
- A câmera não atravessa mais prédios, telhados, pontes, cais, monumentos, postes nem troncos, em todos os modos. A pé, desliza na parede, sobe degraus de até 45 cm e cai das bordas (`earth-core::collision`, `camera/collision.rs`). Falta experimentar na janela.
- Porto e rios ao nível da maré em uma superfície plana. Antes a água era pintada sobre o relevo do fundo e parecia ter ondas paradas; as sombras de prédios sobre ela também saíram (`shaders/water_surface.wgsl`, `sea.wgsl`). O cais do centro fica sempre acima da maré alta.
- Árvores com folhas e cascas de fotos reais (CC0), galhos, três formas por espécie e imagens em 3D ao longe (`layers/vegetation`), e 2.127 palmeiras nas posições do Censo Arbóreo da Prefeitura (`data/regions/recife/vegetation/palms.json`).
- Água do porto e dos rios com as ondas simuladas pelo vento, mais calmas que no mar aberto. Antes era um espelho parado (`shaders/inland_water.wgsl`, `shaders/ocean_surface.wgsl`).
- Centro do Recife em detalhe: Praça do Marco Zero com piso, Rosa dos Ventos, monumento, letreiro e cais; pisos de pedra; 13 pontes; 8 mil postes e lampiões acesos à noite; casario com telhado de barro, arcos e cúpulas (`earth-core::city_details`, `buildings/heritage.rs`, `pipelines/city_details`). Posições do OpenStreetMap e da Prefeitura; alturas e cores são ilustrativas, e a tela avisa.
- Chão do Recife na cor real medida por satélite (CBERS-4A, 2 m, calibrado com o Sentinel-2), com textura de grama, terra, concreto e asfalto perto da câmera, no lugar do verde liso (`earth-core::ground_color`, `ground_rings.rs`, `pipelines/ground_color`). Sob prédios e copas a cor é estimada pelo entorno.
- Versão única com as melhorias feitas em paralelo. Os blocos usados só para projetar sombra podiam ser descartados no mesmo quadro e derrubavam o programa; agora ficam (`viewer.rs`). A fluidez do conjunto ainda não foi medida.
- Fachadas ilustrativas com janelas, varandas, vidro e luzes à noite, em seis tipos escolhidos por uso, altura e área (`layers/facades.rs`, tecla F4). A fachada real é desconhecida, e a tela avisa.
- Sombras do Sol real para prédios, relevo e árvores (`layers/shadows`, tecla X), e cantos mais escuros por oclusão de ambiente (`layers/ambient_occlusion.rs`, F3).
- Céu e névoa calculados pela atmosfera (`layers/sky`, F5) e mar com ondas simuladas pelo vento, espuma e água rasa transparente (`layers/water/ocean.rs`, F6).
- Árvores com tronco, galhos e folhas, e uma árvore para cada copa isolada (`layers/vegetation`).
- Cena desenhada em resolução menor e ampliada com o FSR 1 quando falta fluidez (`layers/upscaling.rs`, F2).
- Nomes de 18.003 lugares e comércios do Recife no mapa e na busca (`earth-core::landmarks`, `pipelines/landmarks`). As outras cidades passam a dever essa etapa.
- Busca de lugares: G, barra ou Ctrl+F, digitar e escolher, com o estado ao lado, como "Recife, PE". São 309 mil lugares do mundo, com os 5.571 municípios do Brasil, tudo offline (`earth-core::search`, `pipelines/places/search_*.py`).
- Rio de Janeiro e João Pessoa com ruas, rios, prédios, margem da praia e árvores. Ainda abaixo do padrão do Recife: a maioria dos prédios sem altura, e falta areia, telhados e aeroporto (`pipelines/capitals.json`).
- Padrão de qualidade das cidades, com o Recife como referência, e conferência automática do que falta em cada uma (`pipelines/city_standard.toml`, `pipelines/check_city.py`).
- Praias na cor real da areia, medida por satélite, no Recife, arredores e Noronha. Acha 72% da areia em Boa Viagem e 80% em Noronha; praias estreitas, como as de Paulista, ainda falham (`earth-core::ground_cover`, `pipelines/ground_cover`).
- Comparação do mapa com seis fotos aéreas reais do Recife, de licença livre. Posições e proporções conferem, e as diferenças de aparência viraram itens do backlog. Imagens e créditos em `data/reference/recife_photos`.
- Dez arquivos com mais de 500 linhas separados por responsabilidade, sem mudar o comportamento e com os mesmos testes, como `camera`, `lod`, `terrain` e `tide_atlas`.
- Pistas de pouso, pistas de táxi e pátios dos aeroportos do Recife e de Noronha, assentados no relevo, com cabeceira e número. As dimensões das pistas vêm do OpenStreetMap e do OurAirports. A pintura e a largura do táxi seguem o padrão da aviação, e a tela avisa. Aparecem junto com as ruas, tecla U (`pipelines/airports`, `earth-core::airports`, `layers/airports.rs`).
- Sentido, faixas, linha central amarela e calçadas nas ruas do Recife e de Noronha, só onde o OpenStreetMap informa, com as medidas do manual do CONTRAN. A tela avisa que a posição das marcas é gerada (`earth-core::streets`, `shaders/streets.wgsl`, `pipelines/streets`).
- Mouse e teclado como no Google Maps, na órbita e no voo livre: arrastar move o mapa preso ao ponteiro, com inércia; a roda e o duplo clique aproximam no ponteiro; Ctrl ou botão direito giram e inclinam; setas deslocam, com Shift giram; + e - aproximam no centro. No chão e no helicóptero nada mudou (`camera/map.rs`, `viewer/navigation.rs`).
- Créditos das fontes fora da tela. A lista completa abre no menu ou com a tecla F1 (`viewer/hud.rs`).
- Maré medida, com o atlas EOT20, no lugar da teórica: no Recife ela varia mais de 2 m, com erro típico de 3,6 cm contra a tábua de 2026. A areia fica no mínimo a 2 m, altura adotada para a maré alta não cobrir a praia (`earth-core::tide_atlas`, `earth-core::terrain`).
- Céu: 8.920 estrelas nas posições reais, brilho do Sol e da Lua, e nuvens com a cobertura da previsão da NOAA. A forma das nuvens é ilustrativa, e elas somem a mais de 3 h da previsão. Tecla Z (`layers/stars.rs`, `layers/clouds.rs`).
- Árvores e mangue no Recife e em Noronha, onde o satélite vê copa. A posição de cada árvore é gerada, e a altura é estimada ou desconhecida, com aviso na tela. Tecla Y (`earth-core::vegetation`, `layers/vegetation.rs`).
- Cor real dos telhados de 150 m² ou mais, onde as datas de satélite concordam: 101.209 prédios no Recife e 33 em Noronha. Fachadas continuam neutras, salvo 139 informadas no OpenStreetMap (`pipelines/building_colors`, `earth-core::buildings`).
- Vista do espaço, acima de 6.000 km, a câmera fica parada entre as estrelas e a Terra gira. Pode ser desligado no menu (`camera.rs`).
- Neve e gelo atuais, com fonte e data na tela. Tecla H (`layers/snow.rs`).
- Relevo do Recife sem a altura dos prédios passa a ser o usado no programa. O anterior fica em `terrain_surface` (`pipelines/terrain/ground`).
- Areia que faltava devolvida à terra no Recife e em Noronha, também onde o relevo tem fundo de mar (`pipelines/water`).
- Mover o mapa não redesenha mais o que já estava pronto: o relevo só troca um bloco quando os quatro pedaços novos chegaram, prédios e ruas mantêm o detalhe carregado e o alcance da qualidade automática não oscila (`earth-core::lod`, `tile_stream.rs`, `quality.rs`).
- Galerias subterrâneas fora do mapa de rios (89,6 km no Recife), lugares repetidos removidos, nome dos oceanos também no hemisfério norte e um código por rio (`pipelines/rivers`, `pipelines/places`, `pipelines/streets`).
- Margem da praia corrigida com 10 datas de satélite: a mediana do erro no Recife caiu de 41 m para 10 m, e em Noronha de 21 m para 13 m (`pipelines/water/shoreline.py`).
- Geradores do atlas de marés, das estrelas e da vegetação (`pipelines/tides`, `pipelines/stars`, `pipelines/vegetation`).
- Ruas, avenidas e pontes sobre o relevo, no Recife, arredores e Noronha. Tecla U (`earth-core::streets`, `earth-viewer/src/streets.rs`).
- Nomes de países, estados, cidades, bairros, praias, ruas e rios, conforme a distância e sem se sobrepor. Tecla I (`names.rs`, `viewer/labels.rs`).
- Rios e lagos visíveis em qualquer maré e hora, desenhados pelos dados de água, e não mais pelo nível do mar (`earth-core::water_layer`, `layers/water.rs`).
- Mar com ondas estimadas pelo vento da previsão, reflexo e cor pela profundidade (`earth-core::waves`, `shaders/sea.wgsl`).
- Margem do mar na linha da praia: o erro medido no satélite caiu de 365 m para 40 m (`earth-core::terrain`).
- Prédios visíveis de longe: casas até 5 km, médios até 9 km e maiores até 20 km. Os distantes viram formas simples com a mesma altura (`earth-core::buildings`).
- Qualidade automática, com meta mínima de 24 FPS, ou fixa em quatro níveis. Tecla Q. Girar parado não processa de novo o que já apareceu (`quality.rs`, `tile_stream.rs`).
- Mouse no estilo agarrar e puxar, com opção de inverter. Setas viram a câmera, J e K mudam a hora e Backspace reinicia. Abrir direto em um lugar funciona em todos os modos (`camera.rs`, `window.rs`).
- Aviso na tela das falhas conhecidas da fonte, como o Morro do Pico (`viewer/hud.rs`).
- Gerador dos prédios do Recife, arredores e Noronha, a partir do levantamento 3D da Prefeitura e do Overture, com altura só quando a fonte informa: 518.953 de 1.748.224 no Recife e nenhuma em Noronha (`pipelines/buildings`).
- Gerador do relevo do Recife sem a altura dos prédios, com a cota oficial da Prefeitura. O erro mediano nos marcos do IBGE caiu de 1,37 m para 1,03 m. (`pipelines/terrain/ground`).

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
