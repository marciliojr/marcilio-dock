# Guia da Marcilio Dock

Este guia repete o passo a passo do [README](../README.md) para quem quer instalar e usar a dock sem mexer no código.

## Antes de instalar

A Marcilio Dock 1.0 funciona no Fedora 45 KDE, em sessão Wayland.

No Konsole, rode:

```bash
echo "$XDG_CURRENT_DESKTOP $XDG_SESSION_TYPE"
```

O resultado precisa conter `KDE` e `wayland`.

## Instalar

1. Baixe `marcilio-dock-1.0.0-1.fc45.x86_64.rpm` em [github.com/marciliojr/marcilio-dock/releases](https://github.com/marciliojr/marcilio-dock/releases).
2. Clique duas vezes no arquivo para abrir o Discover e depois em **Instalar**.
3. Ou, no Konsole:

```bash
cd ~/Downloads
sudo dnf install ./marcilio-dock-1.0.0-1.fc45.x86_64.rpm
```

## Abrir e personalizar

1. Abra **Marcilio Dock** no menu de aplicativos.
2. Use **Ctrl+Alt+O** para abrir a configuração.
3. Na aba **Aparência**, escolha o tema.
4. Na aba **Comportamento**, escolha Flutuante, Auto-ocultar ou Colada na borda.
5. Na aba **Sobre**, confira o autor e as tecnologias.

As capturas da dock, dos temas, do Kickoff, do menu, da miniatura e da configuração estão em [screenshots](screenshots/).
