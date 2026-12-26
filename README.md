# Marcilio Dock

A **Marcilio Dock** é uma dock leve e nativa para o Fedora KDE Plasma 6 em sessão Wayland. Ela fica na borda da tela, abre os seus programas e mostra as janelas que já estão abertas.

Criada por **Marcilio Junior**.

![Marcilio Dock no tema Janela Blue](docs/screenshots/dock.png)

## Motivação

A Marcilio Dock nasceu de um incômodo do dia a dia. As docks de terceiros que eu usava no Fedora KDE, como a Krema e a Crystal Dock, passaram a dar problemas: incompatibilidades com o Plasma 6, travamentos e consumo alto de memória.

Em vez de continuar contornando esses problemas, decidi construir a minha própria dock, com prioridades definidas desde o primeiro dia:

- **Pouco uso de memória**, para a dock ficar aberta o dia todo sem pesar no sistema.
- **Inicialização rápida**, aparecendo e respondendo logo no login.
- **Wayland nativo**, usando `gtk4-layer-shell` e os protocolos do KWin, sem camadas de compatibilidade.
- **Personalização visual de verdade**, com temas prontos e um modo personalizado completo, sem inchar o sistema.

O resultado é escrito em Rust com GTK4 e pensado para ser simples de instalar, ajustar e manter.

## Principais recursos

### Wayland, monitores e posição

- Nativa para Wayland e KDE Plasma 6, com `gtk4-layer-shell`.
- Funciona em vários monitores ao mesmo tempo, ou só no monitor escolhido.
- Fica embaixo, à esquerda ou à direita. Nas laterais, a lista de apps rola e mostra indicadores discretos quando há mais ícones acima ou abaixo.
- Três modos: **Flutuante**, **Auto-ocultar** e **Colada na borda**.

![Dock à esquerda](docs/screenshots/posicao-esquerda.png)

![Dock à direita](docs/screenshots/posicao-direita.png)

### Temas e aparência

Oito temas prontos, cada um com a sua barra, os seus cantos e as cores dos menus:

- **Fruit-27**: barra clara e arredondada, com vidro suave.
- **Fruit Mavericks**: prateleira 3D, cantos quase retos.
- **Fruit Sequoia**: barra escura translúcida, cantos médios.
- **Black Piano**: barra preta, opaca e brilhante.
- **Janela Blue**: barra reta em azul.
- **Janela Oliva**: o mesmo formato reto, em verde oliva.
- **Janela Metal**: barra reta com visual metálico claro.
- **Janela 98**: barra cinza reta, com relevo clássico.

E o modo **Personalizado**:

- **Cor de fundo** livre, com contraste automático do texto nos menus.
- Opacidade, espessura e opacidade do contorno, e arredondamento dos cantos.
- **Efeito Glass**, com desfoque nativo do KWin pelo protocolo `org_kde_kwin_blur_manager`, aplicado à dock, ao menu do botão direito e às pastas rápidas.
- Tamanho dos ícones, zoom e **tamanho geral da dock**.

![Tema Personalizado](docs/screenshots/tema-custom.png)

![Tema Janela Oliva](docs/screenshots/tema-janela-oliva.png)

### Organização

- Apps fixados na dock.
- **Separadores manuais** entre os apps fixados, que podem ser arrastados como os ícones.
- Reordenação **manual** (arrastando na barra), por **nome** ou por **categoria**.
- Atalhos personalizados para executáveis, scripts, AppImage ou arquivos `.desktop`.
- **Pastas rápidas (Stacks)**: fixe uma pasta e clique nela para ver os 15 itens modificados mais recentemente.

### Interação

- Pré-visualização das janelas ao passar o mouse sobre o ícone.
- Pílula com o título do programa acima da dock.
- Animação tátil ao clicar nos ícones.
- **Modo Genius**: a janela se recolhe até o ícone com o efeito de lâmpada mágica do KWin.
- Menu do botão direito com as cores do tema, incluindo a opção **Novo** para abrir outra janela do programa.
- Botão do meio do mouse abre uma nova janela do programa.
- Lançador configurável, com ícone personalizado. O primeiro ícone abre o menu de aplicativos.
- Lixeira, botão de mostrar a área de trabalho e botão de configuração.
- Bandeja opcional com Wi-Fi, som, bateria e relógio.

![Menu do botão direito](docs/screenshots/menu.png)

![Miniatura da janela](docs/screenshots/preview.png)

### Desempenho

- Escrita em Rust com GTK4 e renderização Cairo, escolhida pelo baixo consumo de memória.
- As miniaturas das janelas são reduzidas ao tamanho da pré-visualização em uma thread separada.
- Ao fechar a pré-visualização ou a configuração, a memória liberada volta para o sistema (`malloc_trim`).
- As consultas ao sistema na inicialização rodam fora da thread da interface, então a dock aparece e responde rápido.
- Consumo típico em torno de 40 MB de PSS.

## Compatibilidade

- Fedora KDE Plasma 6
- Sessão Wayland
- GTK 4.14 ou mais novo
- `gtk4-layer-shell`

## Instalação

### 1. Dependências

No Fedora:

```bash
sudo dnf install git rust cargo gcc gtk4-devel gtk4-layer-shell-devel wayland-devel pkgconf-pkg-config
```

### 2. Baixar e instalar

```bash
git clone https://github.com/marciliojr/marcilio-dock.git
cd marcilio-dock
./install.sh
```

O `install.sh` confere as dependências, compila em modo release e instala:

- o programa em `~/.local/lib/marcilio-dock/marcilio-dock`
- o lançador `~/.local/bin/marcilio-dock`, com `GSK_RENDERER=cairo` e `MALLOC_ARENA_MAX=2`
- a inicialização automática no login do Plasma, em `~/.config/autostart/marcilio-dock.desktop`
- o atalho **Marcilio Dock** no menu de aplicativos, que abre a configuração

O processo aparece no monitor do sistema com o nome `marcilio-dock`.

Para abrir agora:

```bash
~/.local/bin/marcilio-dock &
```

Se você usava a versão antiga, a configuração de `~/.config/barra-fedora/config.toml` é copiada automaticamente para `~/.config/marcilio-dock/config.toml` na primeira abertura, sem apagar a original.

### 3. Atualizar

```bash
git pull
./install.sh
```

Depois reinicie a dock pelo botão **Reiniciar dock** da tela de configuração, ou saia da sessão e entre de novo.

### 4. Desinstalar

```bash
./install.sh --uninstall
```

A configuração em `~/.config/marcilio-dock/config.toml` é mantida.

## Configuração

A configuração fica em `~/.config/marcilio-dock/config.toml`.

A tela de configuração, **Marcilio Dock**, abre de três jeitos:

- pelo menu de aplicativos, em **Marcilio Dock**
- pelo atalho **Ctrl+Alt+O**
- pelo botão de configuração na dock, se ele estiver ligado

Ela tem as abas **Aparência**, **Apps e Atalhos**, **Comportamento** e **Sobre**.

No rodapé da tela há os botões **Exportar…** e **Importar…**, que salvam e restauram uma cópia do `config.toml` com os apps fixados, os atalhos e a aparência.

![Tela de configuração](docs/screenshots/configuracao.png)

## Desenvolvimento

```bash
cargo test
cargo build --release
```

O programa compilado fica em `target/release/marcilio-dock`.

Para gerar o RPM:

```bash
sh packaging/build-rpm.sh
```

## Licença

MIT. O texto está em [LICENSE](LICENSE).
