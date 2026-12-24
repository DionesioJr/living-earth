---
name: smart-commit
description: Analisa as mudanças do git em um subprojeto e propõe commits semânticos (Conventional Commits, em português) agrupados por contexto de negócio, executando só após confirmação. Use sempre que o usuário pedir para commitar.
---

# Smart Commit

Analisa os arquivos modificados no git, lê o conteúdo das mudanças quando necessário e cria commits semânticos agrupados por contexto de negócio, em vez de um commit único genérico com tudo junto.

## Passos

1. Execute `git status` para listar todos os arquivos modificados e não rastreados.

2. Execute `git diff --stat` e `git diff --name-only` para obter uma visão geral das alterações.

   * **Arquivos óbvios pelo nome/caminho não precisam de diff de conteúdo** — classifique direto pelo path: lockfiles (`package-lock.json`, `yarn.lock`), migrations geradas (`prisma/migrations/**`), build/assets gerados. Agrupe como `chore`/`build` sem abrir o diff.
   * Para o restante, analise `git diff <arquivo>` apenas quando necessário para entender **o que mudou** no código — não apenas o nome do arquivo. **Leia no máximo 50 linhas de modificações por arquivo** (ex: `git diff <arquivo> | head -n 50`); se o arquivo tiver mais alterações que isso, use o contexto já obtido (nome do arquivo, trecho inicial do diff) para inferir o propósito da mudança em vez de ler o diff completo.
   * **Abra o diff de no máximo 5-8 arquivos por vez.** Se houver mais arquivos com diff necessário, priorize os que são ambíguos pelo path e trate os demais em lotes.

3. Agrupe os arquivos primeiro **por caminho/pasta** (ex: `modules/auth/`, `components/checkout/`) — o path já indica o contexto de negócio na maioria dos casos. Só recorra ao conteúdo do diff (passo 2) quando o agrupamento por path for ambíguo (ex: arquivo em pasta compartilhada/`shared` que na prática pertence a uma feature específica). **Uma mesma funcionalidade pode conter vários arquivos e deve permanecer em um único commit quando fizer sentido.** Exemplos de agrupamento:

   * Mudanças em telas/screens → por fluxo ou funcionalidade (ex: `auth`, `feed`, `checkout`)
   * Mudanças em componentes → por domínio do componente
   * Mudanças em hooks/services → junto com a funcionalidade relacionada
   * Mudanças em navegação/roteamento → commit separado
   * Mudanças em shared/infra → commit separado de infraestrutura
   * Mudanças em assets/config → commit de configuração

4. Para cada grupo, gere uma mensagem de commit seguindo **Conventional Commits**:

   * `feat(escopo):` para novas funcionalidades
   * `fix(escopo):` para correções
   * `refactor(escopo):` para refatorações
   * `chore(escopo):` para configurações e infraestrutura
   * `docs(escopo):` para documentação
   * `style(escopo):` para mudanças visuais/UI

   A mensagem deve descrever **o que foi implementado**, não apenas listar arquivos.

5. Apresente os blocos de commit ao usuário no formato:

   ```
   git add <arquivos>
   git diff --cached --stat
   git commit -m "tipo(escopo): descrição clara do que foi feito"
   ```

6. Pergunte ao usuário se deseja executar os commits ou se quer ajustar algo.

7. Só execute os commits após confirmação explícita do usuário.

## Regras

* Nunca agrupe arquivos de contextos diferentes no mesmo commit sem motivo claro.
* Analise o diff para entender o contexto real da mudança, mas não leia o diff completo de todos os arquivos quando `git diff --stat` e `git diff --name-only` forem suficientes.
* Prefira classificar pelo caminho do arquivo antes de abrir qualquer diff; só leia conteúdo quando o path não deixar claro o contexto.
* Não crie commits separados apenas por arquivo; agrupe arquivos que fazem parte da mesma mudança lógica.
* Não adicione co-author a menos que o projeto normalmente use essa convenção.
* Não execute os commits sem confirmação do usuário.

## Como adaptar a um projeto novo

* Ajuste o idioma das mensagens de commit ao padrão do projeto (este template usa português; troque para inglês se for a convenção do repositório).
* Se o `git` não estiver diretamente no PATH do ambiente (ex: WSL apontando para um Git do Windows), documente o caminho completo do binário a ser usado.
