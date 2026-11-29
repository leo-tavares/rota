# Rota

O Rota nasceu para tornar os testes de API mais simples. Uma ferramenta leve, direta e focada no que realmente importa.

Cliente HTTP para desenvolvedores, feito em Python e Tkinter para Windows 11.

*Suas APIs em teste.*

![O Rota recebe 20 produtos do DummyJSON e mostra o arraste da barra vertical até o fim da resposta JSON.](outputs/media/rota-rolagem-json.gif)

## Funcionalidades principais

- **Enviar e cancelar requisições HTTP e HTTPS.** Escolha um método padrão ou personalizado, configure os parâmetros e cabeçalhos e envie JSON, texto, formulário ou arquivo. Use `Ctrl+Enter` para enviar.
- **Colar parâmetros e cabeçalhos em bloco.** Em **Parâmetros**, cole `limit=20&skip=40`. Em **Cabeçalhos**, cole uma linha `Nome: valor` por campo. **Colar em bloco** cria linhas editáveis e preserva chaves repetidas.
- **Organizar e duplicar requisições.** Crie coleções e subpastas, filtre itens por nome, renomeie e mova itens. Em **Opções → Duplicar**, crie uma cópia independente na mesma pasta para experimentar outra configuração.
- **Reutilizar ambientes e autenticação.** Use `{{variavel}}` na URL, nos cabeçalhos, no corpo ou na autenticação. Pastas e requisições podem herdar o ambiente e as credenciais Basic ou Bearer.
- **Corrigir erros no editor.** Se faltar uma variável, a resposta indica o ambiente e oferece **Editar variável**. Para um erro de sintaxe JSON, o Rota abre a aba **Corpo** e posiciona o cursor na linha e coluna correspondentes.
- **Inspecionar respostas.** Confira status, duração, tamanho e cabeçalhos. A prévia de até 512 KiB oferece JSON formatado, tabelas CSV/TSV e NDJSON, árvore XML, imagem PNG, texto, Raw, Hex e Base64.
- **Buscar na resposta.** Pressione `Ctrl+F` para localizar texto, chaves ou valores, inclusive em tabelas e árvores. Use `Enter` e `Shift+Enter` para navegar entre ocorrências e `Esc` para fechar.
- **Salvar valores da resposta no ambiente.** Selecione um ID ou token no texto e use o botão direito → **Salvar no ambiente**. Em tabelas, clique com o botão direito na célula. O Rota mostra o ambiente de destino e permite marcar o valor como secreto.
- **Compartilhar em JSON.** Importe e exporte requisições, pastas, coleções e ambientes. A exportação preserva as configurações herdadas e omite os campos secretos por padrão.
- **Configurar um proxy HTTP.** Use autenticação Basic opcional, exceções por destino e túnel CONNECT para HTTPS.
- **Salvar o trabalho localmente.** O Rota grava as alterações automaticamente e protege o espaço de trabalho com a conta Windows.

## Como executar

Com Python 3.10 ou superior e Tkinter, execute na raiz do repositório:

```powershell
py outputs/rota.py
```

O aplicativo também funciona com apenas o arquivo [rota.py](outputs/rota.py). Ele usa a biblioteca padrão do Python.

## Testar com DummyJSON

Importe a coleção de exemplo e envie **Listar produtos** para ver sua primeira resposta. As 15 requisições cobrem produtos, cabeçalhos, login, perfil autenticado, renovação de sessão e respostas de erro. [Abrir exemplo e instruções](outputs/examples/dummyjson/README.md)

## Configurar o proxy

Na barra superior, clique em **Proxy desativado**, marque **Usar um proxy HTTP** e informe o servidor e a porta. Se o proxy exigir credenciais, marque **Usar autenticação Basic**. Clique em **Salvar** para aplicar às próximas requisições deste espaço de trabalho.

Em **Conexão direta para**, separe nomes ou IPs por vírgula. Por exemplo, `localhost, 127.0.0.1, *.empresa.com` envia esses destinos diretamente. O padrão `*.empresa.com` cobre os subdomínios. Para incluir o domínio principal, acrescente `empresa.com`.

Para HTTPS, o Rota abre um túnel CONNECT e verifica o certificado da API. A autenticação Basic do proxy é enviada ao proxy pela conexão HTTP. As configurações ficam no espaço de trabalho local, protegido pela conta Windows, e são omitidas das exportações.

## Dados e desenvolvimento

O Rota abre o espaço de trabalho do Relay em `%LOCALAPPDATA%/RelayHTTP/` e importa as coleções já exportadas. Consulte o [guia de desenvolvimento](outputs/AGENTS.md) para os comandos de teste e os pontos de extensão.
