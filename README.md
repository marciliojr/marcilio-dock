# Marcilio Dock

A Marcilio Dock é uma dock para o Fedora KDE Plasma. Ela fica na borda da tela, abre os seus programas e mostra as janelas que já estão abertas.

Criada por **Marcilio Junior**.

![Marcilio Dock no tema janela-blue](docs/screenshots/dock.png)

## O que a dock faz

- Abre o Kickoff a partir do primeiro ícone. O menu aparece acima da dock. Um segundo clique fecha o Kickoff.
- Fixa os programas que você usa todo dia.
- Mostra as janelas abertas, com um ponto embaixo do ícone.
- Agrupa várias janelas do mesmo programa em um ícone, ou mostra um ícone por janela.
- Mostra o título do ícone quando o ponteiro passa por cima.
- Mostra a miniatura da janela aberta.
- Abre o menu do botão direito: novo, minimizar, fechar, fixar, mudar o ícone e remover.
- Fica embaixo, à esquerda ou à direita da tela.
- Funciona nos dois monitores.
- Abre a tela de configuração pelo menu de aplicativos, pelo botão da dock ou pelo atalho **Ctrl+Alt+O**.

![Kickoff acima da dock](docs/screenshots/kickoff.png)

![Menu do botão direito](docs/screenshots/menu.png)

![Miniatura da janela](docs/screenshots/preview.png)

## Compatibilidade

A versão 1.0 foi feita para:

- Fedora 45 KDE
- sessão Wayland
- Plasma 6 e KWin
- GTK 4.14 ou mais novo
- `gtk4-layer-shell`

GNOME, X11 e outras distribuições ficam fora do suporte desta versão.

Quem só instala o RPM não precisa de Rust.

## Como confirmar o Fedora KDE e o Wayland

1. Abra o menu de aplicativos.
2. Abra o **Konsole**.
3. Digite este comando e aperte Enter:

```bash
echo "$XDG_CURRENT_DESKTOP $XDG_SESSION_TYPE"
```

4. O resultado precisa parecer com isto:

```text
KDE wayland
```

Se aparecer `gnome` ou `x11`, esta versão da dock não é para esse computador.

## Instalar pelo Discover

1. Abra a página da versão 1.0: [github.com/marciliojr/marcilio-dock/releases](https://github.com/marciliojr/marcilio-dock/releases)
2. Baixe o arquivo `marcilio-dock-1.0.0-1.fc45.x86_64.rpm`.
3. Abra a pasta **Downloads**.
4. Clique duas vezes no arquivo `.rpm`.
5. O Discover abre. Clique em **Instalar**.
6. Digite a senha do computador quando o Fedora pedir.
7. Espere a instalação terminar.

## Instalar pelo terminal

1. Abra o **Konsole**.
2. Entre na pasta onde o RPM foi baixado:

```bash
cd ~/Downloads
```

3. Instale o pacote:

```bash
sudo dnf install ./marcilio-dock-1.0.0-1.fc45.x86_64.rpm
```

4. Digite a senha e confirme com `s` se o Fedora perguntar.

O pacote instala a dock, o ícone no menu, a tela de configuração e a inicialização automática no login.

## Abrir a dock

Depois de instalar:

1. Abra o menu de aplicativos.
2. Procure **Marcilio Dock**.
3. Clique no nome.

A dock aparece na borda de baixo. No próximo login ela abre sozinha.

Se a dock antiga ainda estiver aberta, saia da sessão e entre de novo.

## Personalizar

A tela de configuração se chama **Marcilio Dock**. Ela abre de três jeitos:

- menu de aplicativos, em **Marcilio Dock**
- atalho **Ctrl+Alt+O**
- botão de configuração na dock, se ele estiver ligado

A tela tem quatro abas:

- **Aparência**: tema, tamanho, zoom, opacidade e posição
- **Apps e Atalhos**: programas fixados e atalhos da dock
- **Comportamento**: modo da dock, monitores e botões fixos
- **Sobre**: autor e tecnologias

![Tela de configuração](docs/screenshots/configuracao.png)

![Aba Sobre](docs/screenshots/sobre.png)

A configuração fica em `~/.config/marcilio-dock/config.toml`. Quem já usava a pasta `~/.config/barra-fedora/` tem os apps fixados e o tema migrados na primeira abertura.

## Temas

Na aba **Aparência**, escolha a predefinição.

### Personalizado

Mantém o visual que você já ajustou. Serve para mudar raio, opacidade, margem e contorno do seu jeito.

![Tema Personalizado](docs/screenshots/tema-custom.png)

### Fruit-27

Barra clara e arredondada, com vidro suave e um contorno visível. Lembra o visual antigo do macOS.

![Tema Fruit-27](docs/screenshots/tema-fruit-27.png)

### Fruit Mavericks

Prateleira 3D, cantos quase retos e a dock colada na borda de baixo.

![Tema Fruit Mavericks](docs/screenshots/tema-fruit-mavericks.png)

### Fruit Sequoia

Barra clara, cantos médios e vidro um pouco mais fechado que o Fruit-27.

![Tema Fruit Sequoia](docs/screenshots/tema-fruit-sequoia.png)

### black-piano

Barra preta, opaca e brilhante, com cantos arredondados.

![Tema black-piano](docs/screenshots/tema-black-piano.png)

### janela-blue

Barra azul reta, no estilo de uma barra de tarefas clássica.

![Tema janela-blue](docs/screenshots/tema-janela-blue.png)

### janela-oliva

O mesmo formato reto, em verde oliva.

![Tema janela-oliva](docs/screenshots/tema-janela-oliva.png)

### janela-metal

Barra reta com visual metálico claro.

![Tema janela-metal](docs/screenshots/tema-janela-metal.png)

### janela-98

Barra cinza reta, no estilo das janelas do fim dos anos 90.

![Tema janela-98](docs/screenshots/tema-janela-98.png)

## Modos e posições

Na aba **Comportamento**:

- **Flutuante**: a dock fica afastada da borda.
- **Auto-ocultar**: a dock some e volta quando o ponteiro chega na borda.
- **Colada na borda**: a dock ocupa a borda e as janelas não cobrem essa faixa.

![Modo flutuante](docs/screenshots/modo-flutuante.png)

![Modo auto-ocultar](docs/screenshots/modo-auto-ocultar.png)

![Dock escondida no auto-ocultar](docs/screenshots/modo-auto-ocultar-escondida.png)

![Modo colada na borda](docs/screenshots/modo-dodge.png)

A dock também pode ficar à esquerda ou à direita.

![Dock à esquerda](docs/screenshots/posicao-esquerda.png)

![Dock à direita](docs/screenshots/posicao-direita.png)

## Compilar

Isto é só para quem quer gerar o programa a partir do código. Para usar a dock, o RPM basta.

No Fedora 45:

```bash
sudo dnf install rust cargo gcc gtk4-devel gtk4-layer-shell-devel wayland-devel pkgconf-pkg-config
git clone https://github.com/marciliojr/marcilio-dock.git
cd marcilio-dock
cargo build --release --locked
```

O programa fica em `target/release/marcilio-dock`. Precisa de Rust 1.93 ou mais novo.

Para gerar o RPM:

```bash
sh packaging/build-rpm.sh
```

O arquivo sai em `dist/`.

## Instalar a partir do código, só para o seu usuário

Este caminho não usa `sudo` e não mexe em `/usr`. A dock fica em `~/.local/bin`, com o nome **marcilio-dock**.

### 1. Instalar as dependências

```bash
sudo dnf install rust cargo gcc gtk4-devel gtk4-layer-shell-devel wayland-devel pkgconf-pkg-config
```

Se o pacote `gtk4-layer-shell` não estiver instalado no sistema, a biblioteca `libgtk4-layer-shell.so.0` precisa ficar em `~/.local/lib/marcilio-dock/`. O lançador do passo 3 já procura essa pasta.

### 2. Compilar

```bash
git clone https://github.com/marciliojr/marcilio-dock.git
cd marcilio-dock
cargo build --release --locked
install -Dm755 target/release/marcilio-dock ~/.local/bin/marcilio-dock-bin
```

### 3. Criar o lançador

Crie `~/.local/bin/marcilio-dock` com este conteúdo:

```sh
#!/bin/sh
export LD_LIBRARY_PATH="$HOME/.local/lib/marcilio-dock${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
# Renderizador Cairo: usa bem menos memória que Vulkan ou GL.
: "${GSK_RENDERER:=cairo}"
export GSK_RENDERER
# Menos arenas do malloc: menos memória reservada parada.
: "${MALLOC_ARENA_MAX:=2}"
export MALLOC_ARENA_MAX
exec "$HOME/.local/bin/marcilio-dock-bin" "$@"
```

Depois deixe o lançador executável:

```bash
chmod +x ~/.local/bin/marcilio-dock
```

### 4. Abrir junto com o Plasma

Crie `~/.config/autostart/marcilio-dock.desktop`:

```ini
[Desktop Entry]
Type=Application
Name=Marcilio Dock
Comment=Inicia a Marcilio Dock ao entrar na sessão
Exec=/home/SEU_USUARIO/.local/bin/marcilio-dock
Icon=marcilio-dock
Terminal=false
X-KDE-autostart-after=panel
OnlyShowIn=KDE;
```

Troque `SEU_USUARIO` pelo seu nome de usuário. Deixe só este arquivo de inicialização. Se existir um `barra-fedora.desktop` antigo em `~/.config/autostart/`, apague, senão duas docks tentam abrir.

A tela de configuração aparece no menu de aplicativos como **Marcilio Dock** na primeira vez que a dock abre.

### 5. Atualizar

```bash
git pull
cargo build --release --locked
install -Dm755 target/release/marcilio-dock ~/.local/bin/marcilio-dock-bin
pkill -f marcilio-dock-bin
~/.local/bin/marcilio-dock &
```

O botão **Reiniciar dock** da tela de configuração também reabre a dock pelo lançador `~/.local/bin/marcilio-dock`.

### 6. Desinstalar

```bash
pkill -f marcilio-dock-bin
rm -f ~/.local/bin/marcilio-dock ~/.local/bin/marcilio-dock-bin
rm -f ~/.config/autostart/marcilio-dock.desktop
rm -f ~/.local/share/applications/marcilio-dock-settings.desktop
rm -rf ~/.local/lib/marcilio-dock
```

A configuração fica em `~/.config/marcilio-dock/config.toml`. Ela não é apagada por esses comandos. Apague essa pasta só se quiser perder os ajustes.

## Licença

MIT. O texto está em [LICENSE](LICENSE).
