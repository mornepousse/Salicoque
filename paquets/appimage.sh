#!/bin/sh
# Construit dist/Salicoque-x86_64.AppImage. Demande cargo-zigbuild (pour un
# programme qui marche aussi sur les Linux de 2020), curl et mksquashfs.
set -eu
cd "$(dirname "$0")/.."
cible=${CARGO_TARGET_DIR:-target}
version=20251108
somme=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

cargo zigbuild --release --locked --target x86_64-unknown-linux-gnu.2.31

d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
curl -sSfL -o "$d/runtime" "https://github.com/AppImage/type2-runtime/releases/download/$version/runtime-x86_64"
echo "$somme  $d/runtime" | sha256sum -c -

r=$d/AppDir
install -Dm755 "$cible/x86_64-unknown-linux-gnu/release/salicoque" "$r/usr/bin/salicoque"
install -Dm644 paquets/salicoque.desktop "$r/usr/share/applications/salicoque.desktop"
install -Dm644 assets/icone.png "$r/usr/share/icons/hicolor/256x256/apps/salicoque.png"
ln -s usr/bin/salicoque "$r/AppRun"
ln -s usr/share/applications/salicoque.desktop "$r/salicoque.desktop"
ln -s usr/share/icons/hicolor/256x256/apps/salicoque.png "$r/salicoque.png"
ln -s salicoque.png "$r/.DirIcon"
mksquashfs "$r" "$d/fs" -root-owned -noappend -comp zstd -quiet -no-progress

mkdir -p dist
cat "$d/runtime" "$d/fs" > dist/Salicoque-x86_64.AppImage
chmod +x dist/Salicoque-x86_64.AppImage
ls -l dist/Salicoque-x86_64.AppImage
