# Configurando o mGBA

Abra **Automações → mGBA**. Ali você liga a automação, escolhe a pasta dos saves e vê o que foi detectado. As capas dos jogos se configuram na **Biblioteca**.

- [Qual arquivo é sincronizado](#qual-arquivo-é-sincronizado)
- [Pasta dos saves](#pasta-dos-saves)
- [Capas dos jogos](#capas-dos-jogos)
- [Formato do JSON de capas](#formato-do-json-de-capas)
- [Limitações](#limitações)

## Qual arquivo é sincronizado

Só o **`.sav`**, o save do próprio jogo (a memória interna do cartucho). Cada `.sav` é uma unidade de sync, e o nome do arquivo é o nome do save na nuvem.

Ficam de fora: ROMs (`.gba`), save states (`.ss1`, `.ss2`…) e qualquer outro arquivo da pasta. Para o mesmo jogo ser reconhecido em duas máquinas, o `.sav` precisa ter o **mesmo nome** nas duas (o mGBA nomeia o save a partir da ROM, então use o mesmo nome de ROM).

> O `.sav` só existe depois que o jogo **salva dentro do jogo** (o menu de salvar do próprio jogo). Salvar apenas um save state do mGBA não cria o arquivo.

## Pasta dos saves

Por padrão o mGBA grava o `.sav` **na mesma pasta da ROM**. Só grava em outro lugar se você definir uma pasta em **Configurações → Diretórios** (opção `savegamePath`).

O app tenta achar a pasta por você, lendo os arquivos do mGBA (`config.ini` e `qt.ini`):

| Origem | Como funciona |
|---|---|
| **Configurada no mGBA** | se `savegamePath` estiver definida, é usada automaticamente |
| **ROM recente** | senão, o app sugere as pastas das ROMs abertas recentemente. Clique em **Usar esta** na que tem os seus jogos |

Ou escolha a pasta manualmente com **Procurar**. Pode apontar para a pasta ou para um arquivo dentro dela (a ROM, por exemplo).

Onde o app procura a configuração do mGBA:

| Sistema | Pasta |
|---|---|
| Windows | `%APPDATA%\mGBA` |
| Linux | `~/.config/mgba` |
| Linux (Flatpak) | `~/.var/app/io.mgba.mGBA/config/mgba` |

A pasta das ROMs costuma ter muitos outros arquivos. Por isso o app monitora **só o nível de cima** dela e **só arquivos `.sav`**: baixar ou mover outras coisas ali não dispara sincronização.

Enquanto o mGBA está aberto, downloads e exclusões esperam (status **Aguardando**), para o app nunca trocar o save debaixo do emulador. No Windows, o `.sav` em uso também fica **Aguardando**.

## Capas dos jogos

Na biblioteca, passe o mouse sobre um save de GBA e clique no ícone de imagem. Você pode:

- **colar a URL da imagem**: o app baixa e guarda uma cópia, então a capa continua funcionando mesmo que o link saia do ar;
- **escolher um arquivo** de imagem do computador;
- **remover** a capa.

Para vários jogos de uma vez, use **Importar capas** no topo da seção do mGBA e informe a **URL** ou o **arquivo** de um JSON ([formato](#formato-do-json-de-capas)). O app procura os jogos pelo nome e **baixa só as capas dos saves que você tem**; o relatório mostra o que foi aplicado, o que não correspondeu a nenhum save e o que falhou.

- Formatos aceitos: PNG, JPEG, WebP e GIF, até 8 MB. SVG não é aceito de propósito.
- Colar o link de uma **página** (em vez do link direto da imagem) é detectado, com uma mensagem explicando.
- As capas ficam **só neste computador**, em `covers/` ([dados locais](local-data.md)). Elas não vão para a nuvem: em outra máquina, importe o mesmo JSON.

## Formato do JSON de capas

Nome do jogo → endereço da imagem:

```json
{
  "Pokemon - Emerald Version": "https://site.com/emerald.png",
  "Zelda - The Minish Cap": "capas/zelda.jpg"
}
```

Ou uma lista (as chaves `title`/`name`/`game` e `cover`/`image`/`url` são aceitas, inclusive em português: `titulo`/`nome`, `capa`/`imagem`):

```json
[
  { "title": "Pokemon - Emerald Version", "cover": "https://site.com/emerald.png" },
  { "title": "Zelda - The Minish Cap", "cover": "capas/zelda.jpg" }
]
```

Um objeto com a lista dentro (`covers`, `games`, `items`, `capas` ou `jogos`) também funciona.

**Como os nomes são casados com os saves:**

1. Compara ignorando maiúsculas, pontuação e o que está entre parênteses ou colchetes (região, revisão): `Pokemon - Emerald Version (USA, Europe)` casa com `pokemon emerald version`.
2. Se não houver igual, aceita um nome que **comece com o outro**, desde que só **um** save sirva. Ambíguo (por exemplo, duas versões de FireRed) não recebe nada, para não colocar a capa errada. Nesse caso use a capa individual.
3. O ID completo do save (`gba/saves/<nome>`) também vale como chave.

**Caminhos relativos** contam a partir do JSON: de uma URL, relativos àquela URL; de um arquivo, relativos à pasta dele. Um JSON vindo da **internet só pode apontar para URLs**: ele nunca consegue fazer o app ler arquivos do seu computador.

## Limitações

- Só `.sav`. Save states não são sincronizados.
- Uma pasta por vez, e só o nível de cima dela (sem subpastas).
- O mGBA em modo portátil (config ao lado do executável) não é detectado automaticamente; escolha a pasta à mão.
- Capas não são sincronizadas entre máquinas.
