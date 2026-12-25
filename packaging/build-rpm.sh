#!/bin/sh
# Gera o RPM da Marcilio Dock. Se as bibliotecas de desenvolvimento não
# estiverem instaladas, empacota o binário já compilado.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
version=1.0.0
top="$root/packaging/rpmbuild"
dist="$root/dist"
rm -rf "$top"
mkdir -p "$top/BUILD" "$top/RPMS" "$top/SOURCES" "$top/SPECS" "$top/SRPMS" "$dist"

if pkg-config --exists gtk4 gtk4-layer-shell; then
  tar -C "$root" --exclude=target --exclude=dist --exclude=packaging/rpmbuild --exclude=.git \
    -czf "$top/SOURCES/marcilio-dock-$version.tar.gz" \
    --transform "s,^,marcilio-dock-$version/," \
    Cargo.toml Cargo.lock LICENSE assets config protocols src packaging
  rpmbuild -bb --define "_topdir $top" "$root/packaging/marcilio-dock.spec"
else
  stage=$(mktemp -d)
  mkdir -p "$stage/marcilio-dock-$version-prebuilt/packaging" "$stage/marcilio-dock-$version-prebuilt/assets"
  cp "$root/target/release/marcilio-dock" "$stage/marcilio-dock-$version-prebuilt/"
  cp "$root/LICENSE" "$stage/marcilio-dock-$version-prebuilt/"
  cp "$root/packaging/marcilio-dock" "$root/packaging/"*.desktop "$stage/marcilio-dock-$version-prebuilt/packaging/"
  cp "$root/assets/dock-settings.svg" "$stage/marcilio-dock-$version-prebuilt/assets/"
  tar -C "$stage" -czf "$top/SOURCES/marcilio-dock-$version-prebuilt.tar.gz" "marcilio-dock-$version-prebuilt"
  rm -rf "$stage"
  rpmbuild -bb --define "_topdir $top" "$root/packaging/marcilio-dock-prebuilt.spec"
fi

cp "$top"/RPMS/*/*.rpm "$dist/"
echo "RPM em $dist"
