# Rota

O Rota nasceu para tornar os testes de API mais simples. Uma ferramenta leve, direta e focada no que realmente importa.

Cliente HTTP para desenvolvedores, feito em Python e Tkinter para Windows 11.

*Suas APIs em teste.*

![Consulta a 20 produtos no Rota, com os parâmetros ativos e a rolagem da resposta JSON.](outputs/media/rota-controles.gif)

## Funcionalidades principais

- **Enviar e cancelar requisições HTTP e HTTPS.** Escolha um método padrão ou personalizado, configure os parâmetros e cabeçalhos e envie JSON, texto, formulário ou arquivo. Use `Ctrl+Enter` para enviar.
- **Colar parâmetros e cabeçalhos em bloco.** Em **Parâmetros**, cole `limit=20&skip=40`. Em **Cabeçalhos**, cole uma linha `Nome: valor` por campo. **Colar em bloco** cria linhas editáveis e preserva chaves repetidas.
- **Organizar e duplicar requisições.** Crie coleções e subpastas, filtre itens por nome, renomeie e mova itens. Em **Opções → Duplicar**, crie uma cópia independente na mesma pasta para experimentar outra configuração.
- **Reutilizar ambientes e autenticação.** Use `{{variavel}}` na URL, nos cabeçalhos, no corpo ou na autenticação. Credenciais Basic e Bearer configuradas na aba **Autenticação** exigem autorização por protocolo, host e porta.
- **Corrigir erros no editor.** Se faltar uma variável, a resposta indica o ambiente e oferece **Editar variável**. Para um erro de sintaxe JSON, o Rota abre a aba **Corpo** e posiciona o cursor na linha e coluna correspondentes.
- **Inspecionar respostas.** Confira status, duração, tamanho e cabeçalhos. A prévia de até 512 KiB oferece JSON formatado, tabelas CSV/TSV e NDJSON, árvore XML, imagem PNG, texto, Raw, Hex e Base64.
- **Buscar na resposta.** Pressione `Ctrl+F` para localizar texto, chaves ou valores, inclusive em tabelas e árvores. Use `Enter` e `Shift+Enter` para navegar entre ocorrências e `Esc` para fechar.
- **Salvar valores da resposta no ambiente.** Selecione um ID ou token no texto e use o botão direito → **Salvar no ambiente**. Em tabelas, clique com o botão direito na célula. O Rota mostra o ambiente de destino e permite marcar o valor como secreto.
- **Compartilhar em JSON.** Importe e exporte requisições, pastas, coleções e ambientes. A prévia de exportação oculta os segredos reconhecidos e permite revisar os demais valores antes de salvar.
- **Configurar um proxy HTTP ou HTTPS.** Use autenticação Basic opcional, exceções por destino e túnel CONNECT para APIs HTTPS.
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

Na barra superior, clique em **Proxy**, ative o proxy e informe o protocolo, o servidor e a porta. Se o proxy exigir credenciais, marque **Usar autenticação Basic**. Clique em **Salvar** para aplicar às próximas requisições deste espaço de trabalho.

Em **Conexão direta para**, separe nomes ou IPs por vírgula. Por exemplo, `localhost, 127.0.0.1, *.empresa.com` envia esses destinos diretamente. O padrão `*.empresa.com` cobre os subdomínios. Para incluir o domínio principal, acrescente `empresa.com`.

Com proxy **HTTPS**, o Rota valida o certificado do proxy antes de enviar as credenciais. Para uma API HTTPS, também valida o certificado da API dentro do túnel CONNECT. Proxies **HTTP** com autenticação Basic exigem confirmação explícita porque as credenciais trafegam sem criptografia até o proxy, inclusive quando a API usa HTTPS. Essa confirmação também é necessária para configurações antigas.

## Autorizar e compartilhar credenciais

Antes do primeiro envio com credenciais configuradas na aba **Autenticação**, confira a origem que aparece no Rota. Escolha se deseja autorizar essa origem, enviar sem a credencial ou cancelar. A decisão vale para o protocolo, o host e a porta depois de resolver as variáveis de ambiente. Exportações e importações não transferem autorizações.

Ao exportar uma coleção, confira a prévia do JSON. Com **Incluir segredos** desmarcado, o Rota oculta os valores de campos sensíveis reconhecidos e omite corpos JSON que não consegue analisar. Para ocultar um valor em texto livre ou em um campo com nome próprio da API, selecione-o na prévia e clique em **Ocultar seleção**. As mudanças na prévia se aplicam ao arquivo exportado.

## Dados e desenvolvimento

O Rota abre o espaço de trabalho do Relay em `%LOCALAPPDATA%/RelayHTTP/` e importa as coleções já exportadas. As preferências de rede ficam no espaço de trabalho protegido pela conta Windows. Consulte o [guia de desenvolvimento](outputs/AGENTS.md) para os comandos de teste e os pontos de extensão.
