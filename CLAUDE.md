# CLAUDE.md

Orientação para o Claude Code em `earth/`. As regras gerais ficam no [`CLAUDE.md`](../CLAUDE.md) da raiz do monorepo.

## Preferências do usuário

- Idioma: português do Brasil, em texto e em voz.
- Voz em chamada, na primeira fala e nesta ordem:
  1. Mudar o idioma da fala para português do Brasil (`pt-BR`). Nunca português de Portugal nem outro sotaque.
  2. Escolher a voz `Airy`, feminina e suave, aprovada pelo usuário em 25/12/2026. Se ela não existir, outra feminina com sotaque brasileiro. Não usar a `Rounded`: soa com sotaque francês e foi recusada em 25/12/2026.
  3. Falar um pouco mais rápido e ser breve. Manter a voz se a linha cair e voltar, e não trocar sem o usuário pedir.
- Quem coordena não controla a voz. Se uma chamada começar com outra voz, repetir os três passos acima para a assistente da chamada na primeira resposta.
- Em chamada, contar sempre em voz alta o que apareceu na tela, em resumo, sem pedir que o usuário leia.
- Não abrir o mapa (janela do programa) sem o usuário pedir.
- Não iniciar tarefa nova sem o usuário pedir, mesmo que ela seja a próxima da fila. O que já está em execução vai até o fim, com conferência e commit. Pedido em 25/12/2026.
- Exceção: o Recife é prioridade. Tudo o que melhora o realismo do Recife segue sozinho, uma etapa após a outra, em paralelo quando não mexer nos mesmos arquivos. Cidades novas e o resto continuam esperando pedido. Decidido em 25/12/2026. **Suspensa desde 26/12/2026, 16h50**: nenhuma tarefa nova, nem do Recife, até o usuário pedir. Só registrar no backlog. As que já rodavam vão até o fim. Continuam permitidos o conserto de problema sério, como o da abertura, e a correção dos débitos técnicos já relatados.
- **Prioridade desde 26/12/2026: qualidade mais alta (perfil Máximo) com mais de 24 FPS nesta máquina.** Otimizar sem cortar: nenhum detalhe, alcance ou resolução diminui sem a permissão do usuário. O tempo ganho serve para melhorar e criar mais detalhes. Substitui a regra de 25/12/2026 que aceitava FPS baixo.
- A luz é sempre natural, como o planeta realmente é. Decidido em 25/12/2026.
- **O critério é o mundo real, não o gosto, em todo o mapa**: nuvem, água, rua, prédio e planta são comparados com como são de verdade, por foto de fonte confiável ou observação do lugar, e voltam para correção até ficarem o mais próximo possível. Não perguntar ao usuário se está bonito. Decidido em 27/12/2026.

## Idioma do código

- Todo o código em inglês: variáveis, funções, tipos, módulos, chaves de dados e de configuração.
- Nomes de arquivos e pastas em inglês, incluindo documentos.
- Padrões e convenções em inglês, incluindo o escopo dos commits (`core`, `viewer`, `terrain`).
- Textos que o usuário vê na tela continuam em português do Brasil.

## Usar o que já existe

- Antes de construir algo, procurar dado, modelo ou biblioteca pronta e usar, se a licença permitir guardar e distribuir. Vale para todas as cidades, principalmente as que ainda não começaram.
- O programa funciona todo offline, com dados guardados na pasta do jogo. Internet só para baixar e atualizar dados, nunca para desenhar. Decidido pelo usuário em 25/12/2026.
- Construir do zero só quando não houver opção que sirva, dizendo o que foi procurado e por que não serviu.

## Padrão das cidades

- Toda cidade tem a mesma qualidade do Recife. Os critérios e as etapas ficam em [`pipelines/city_standard.toml`](./pipelines/city_standard.toml), que é a referência: ler antes de criar ou alterar qualquer cidade.
- Cidade nova só é entregue quando `python pipelines/check_city.py <cidade>` não aponta nada faltando. O que nenhuma fonte tiver fica registrado no backlog, com o que foi procurado. O usuário não precisa pedir etapa por etapa.
- Melhoria feita em uma cidade entra no `city_standard.toml` no mesmo dia. As outras passam a dever essa etapa, e a conferência mostra quais.
- Não criar cidade nova até o usuário pedir. Primeiro aprimorar as que já existem. Decidido em 25/12/2026 e confirmado em 27/12/2026.

## Qualidade mínima

- As imagens em `data/reference/quality`, enviadas pelo usuário em 25/12/2026, são o mínimo aceito em todo o mapa: `facade_modern.png` e `facade_residential.png` para fachadas, `vegetation.png` para plantas. São alvo visual: nada delas entra no programa.
- Fachada: parede com material real e juntas, janela recuada na parede com caixilho e vidro que reflete, sacada com profundidade e guarda-corpo, persianas e painéis variando, sombra real dentro dos vãos, calha, rufo e térreo com entrada.
- Toda entrega de prédio ou planta traz a foto do mapa ao lado da referência e diz, item por item, o que ficou igual e o que falta. Abaixo da referência, volta para correção ou fica registrado no backlog como pendente. O tipo de prédio continua o do lugar: a referência define o nível de detalhe, não o estilo.

## Conferência com o mundo real

- Toda rua feita ou alterada passa por um agente de comparação antes de ser dada como pronta, pedido e autorizado pelo usuário em 25/12/2026. Ele olha a mesma rua no Google Maps e no Street View, do mesmo ponto e direção, e lista as diferenças com o nosso mapa. Entrega grande é conferida pelas ruas principais de cada bairro e por uma amostra das outras.
- O agente usa o navegador só para olhar, no ritmo de uma pessoa. Imagem, textura, cor, medida e posição do Google não são guardadas nem entram no programa: a correção vem de dado aberto, foto livre ou foto do usuário.
- Comparação com foto usa sempre mais de uma, de autores e datas diferentes, e de fonte confiável: primeiro órgãos públicos e acervos oficiais (Prefeitura do Recife, IPHAN, governo), depois Wikimedia Commons com autor, data e lugar identificados. Foto sem data ou lugar confirmado não serve de prova. Quando as fotos discordam, vale a mais recente, e a diferença é dita na entrega. Pedido em 26/12/2026.
- Não pedir fotos ao usuário: quando faltar referência, olhar o lugar no navegador. Pedido em 26/12/2026.
- A lista de ruas num raio de 20 km do Marco Zero é [`street_checklist.csv`](./street_checklist.csv), gerada por `pipelines/streets/checklist.py`, que mantém o andamento. A conferência começa no Marco Zero e avança um quilômetro por vez, e a lista é atualizada a cada rua.
- As diferenças entram no backlog por nota ICE, e a rua volta para correção até não sobrar diferença grande.

## Imagens de teste

- Toda imagem de teste, inclusive de tarefa delegada, fica em `screenshot/tests/<data>_<tarefa>/`, com a hora no início do nome, para o usuário acompanhar o que está sendo construído. Pedido em 25/12/2026.
- A pasta fica fora do Git. Quem apaga é o usuário, ou a sessão que coordena quando ele pedir.

## Tamanho dos arquivos

- Nenhum arquivo de código passa de 500 linhas, contando os testes. Passou disso, é sinal de responsabilidades misturadas: separar por assunto, não cortar no meio só para caber.
- Vale para arquivo novo e para arquivo alterado. Toda tarefa delegada leva esta regra no pedido, e a conferência antes do commit mede o tamanho.
- Os que já passavam do limite em 25/12/2026 estão no débito técnico do [`backlog.md`](./backlog.md) até serem separados.

## Git

- Só código e documentação entram no Git. Dados baixados ou gerados (`data/`) ficam apenas na pasta do jogo.
- Alteração concluída e que passou na verificação pode ter o commit feito sem pedir autorização. Em andamento, sem verificar ou com falha, não entra. Vale só para commit: push e branch continuam dependendo de pedido. Esta regra prevalece sobre a confirmação exigida pela skill smart-commit.

## Nomes de pastas

Cada assunto tem um nome só, igual em todo lugar: `terrain`, `water`, `rivers`, `streets`, `buildings`, `places`, `weather`.

- `pipelines/<assunto>`: código que gera. Quando planeta e regiões têm geradores diferentes, `global` e `regional` dentro dele.
- `data/<assunto>`: resultado do planeta.
- `data/regions/<região>/<assunto>`: resultado da região.
- `data/source/<fonte ou assunto>`: arquivo original baixado.

## Histórico e pendências

- Entrega com commit entra no [`changelog.md`](./changelog.md). O que falta, com status, fica no [`backlog.md`](./backlog.md). Os dois são atualizados na mesma hora da mudança, pela sessão que coordena.

## Divisão do trabalho entre as contas

Vale só para a sessão do Windows, que coordena. Quem recebe uma tarefa executa por conta própria, sem delegar.

- A sessão do Windows coordena, confere, faz os commits e abre as janelas para o usuário. A execução usa as três contas: Windows, Ubuntu e Debian.
- Antes de cada tarefa nova, medir o uso das três contas na sessão de 5 horas e entregar à de menor uso. Quando os usos se igualam, dividir entre elas. Tarefas que não mexem nos mesmos arquivos podem andar em paralelo.
- Tarefa delegada usa por padrão o modelo Sonnet 5.6 com esforço médio, salvo pedido diferente do usuário.
- Na conta do Windows, a tarefa roda em um processo separado (`claude -p`), sem ocupar a sessão que coordena.
- Tarefa iniciada termina na conta em que começou.
- Duas tarefas nunca editam os mesmos arquivos ao mesmo tempo.
- Conferir pelo mais barato primeiro: compilar, testes, clippy e fotos. Tarefa delegada não mede velocidade. A fluidez é medida uma vez só, no conjunto já junto, com o computador livre. Definido pelo usuário em 25/12/2026.
- Tarefa concluída: depois do commit, apagar as cópias de trabalho e os arquivos temporários dela, sem perguntar de novo. Antes, conferir que o código está no Git, que os dados estão em `data/` e que as imagens de teste estão na pasta fixa, e guardar o script ou a lista que ainda serve. Nunca apagar o que é de tarefa em andamento. Regra do usuário, em 26/12/2026.
- Tarefa delegada tira no máximo 8 fotos finais. Mais que isso trava a fila da placa de vídeo e atrasa a entrega.
- Espaço em disco: uma tarefa só para quando restar 1 GB livre. Acima disso, continua. Definido pelo usuário em 25/12/2026.
