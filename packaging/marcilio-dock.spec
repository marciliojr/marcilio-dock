%global debug_package %{nil}

Name:           marcilio-dock
Version:        1.0.0
Release:        1%{?dist}
Summary:        Marcilio Dock para Fedora KDE Plasma
License:        MIT
URL:            https://github.com/marciliojr/marcilio-dock
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  gtk4-devel
BuildRequires:  gtk4-layer-shell-devel
BuildRequires:  wayland-devel
BuildRequires:  pkgconf-pkg-config

Requires:       gtk4
Requires:       gtk4-layer-shell
Requires:       plasma-workspace
Requires:       kwin
Requires:       libwayland-client

%description
Marcilio Dock é uma dock para o Fedora KDE Plasma em sessão Wayland.
Criada por Marcilio Junior.

%prep
%autosetup

%build
cargo build --release --locked

%install
install -Dpm 0755 target/release/marcilio-dock %{buildroot}%{_libexecdir}/marcilio-dock
install -Dpm 0755 packaging/marcilio-dock %{buildroot}%{_bindir}/marcilio-dock
install -Dpm 0644 packaging/marcilio-dock.desktop %{buildroot}%{_datadir}/applications/marcilio-dock.desktop
install -Dpm 0644 packaging/marcilio-dock-settings.desktop %{buildroot}%{_datadir}/applications/marcilio-dock-settings.desktop
install -Dpm 0644 packaging/marcilio-dock-autostart.desktop %{buildroot}%{_sysconfdir}/xdg/autostart/marcilio-dock.desktop
install -Dpm 0644 assets/dock-settings.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/marcilio-dock.svg
install -Dpm 0644 LICENSE %{buildroot}%{_licensedir}/marcilio-dock/LICENSE

%files
%license LICENSE
%{_bindir}/marcilio-dock
%{_libexecdir}/marcilio-dock
%{_datadir}/applications/marcilio-dock.desktop
%{_datadir}/applications/marcilio-dock-settings.desktop
%config(noreplace) %{_sysconfdir}/xdg/autostart/marcilio-dock.desktop
%{_datadir}/icons/hicolor/scalable/apps/marcilio-dock.svg

%changelog
* Fri Dec 25 2026 Marcilio Junior <marciliojr@localhost> - 1.0.0-1
- Versão 1.0 da Marcilio Dock.
