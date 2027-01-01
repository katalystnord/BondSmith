#!/bin/sh
# Run by make-packages.sh in its container: /work/src has the source, and /dist gets the packages.
set -eu
export TZ=UTC
umask 022
name=bondsmith-egui
packaging=apps/egui/packaging
download=/work/download

fetch() { # file, address, SHA-256
    if ! echo "$3  $download/$1" | sha256sum -c --quiet - 2>/dev/null; then
        curl -fsSL -o "$download/$1.part" "$2"
        echo "$3  $download/$1.part" | sha256sum -c --quiet - || {
            echo "$1 is not the file it should be; refusing it" >&2
            exit 1
        }
        mv "$download/$1.part" "$download/$1"
    fi
}
github=https://github.com
fetch appimagetool $github/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
fetch runtime $github/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
# RDKit as BondSmith's own release has it, built from native/rdkit-bridge, with its licenses.
fetch bondsmith.deb $github/jameshyojaelee/BondSmith/releases/download/v1.3.3/BondSmith-Linux-x64.deb \
    2652d26ac5a140cf50799b87ddc8ac71680571f68f42737efea2350b943dc0b2
chmod +x $download/appimagetool

cargo build --locked --release -p $name
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# The number of commits makes each build newer than the one before, which apt goes by.
debian="$version+git$COUNT.$COMMIT"

# ---- The program and what it reads, the same for both packages ----------------------------------

rm -rf /work/tree /work/official /work/AppDir /work/deb
tree=/work/tree
dpkg-deb -x $download/bondsmith.deb /work/official
home=$tree/usr/lib/$name
doc=$tree/usr/share/doc/$name
mkdir -p $tree/usr/bin "$home/assets" "$home/samples/bmrb" "$doc/licenses"
install -m 755 -s /work/target/release/$name "$home/$name"
ln -s ../lib/$name/$name $tree/usr/bin/$name
install -m 644 /work/official/usr/lib/libchem_rdkit.so "$home/libchem_rdkit.so"
cp -r config/styles "$home/styles"
cp -r assets/fonts "$home/assets/fonts"
for sample in /work/official/usr/lib/BondSmith/samples/bmrb/*; do
    cp -r "tests/oracle/fixtures/bmrb/$(basename "$sample")" "$home/samples/bmrb/"
done

install -D -m 644 $packaging/$name.desktop $tree/usr/share/applications/$name.desktop
install -D -m 644 $packaging/$name.xml $tree/usr/share/mime/packages/$name.xml
install -D -m 644 $packaging/com.katalystnord.bondsmith_egui.metainfo.xml \
    $tree/usr/share/metainfo/com.katalystnord.bondsmith_egui.metainfo.xml
icons=apps/desktop/src-tauri/icons
install -D -m 644 $icons/32x32.png $tree/usr/share/icons/hicolor/32x32/apps/$name.png
install -D -m 644 $icons/128x128.png $tree/usr/share/icons/hicolor/128x128/apps/$name.png
install -D -m 644 $icons/128x128@2x.png $tree/usr/share/icons/hicolor/256x256/apps/$name.png

cp -r /work/official/usr/lib/BondSmith/assets/licenses/rdkit-bridge "$doc/licenses/"
python3 $packaging/licenses.py $name >"$doc/licenses/rust-crates.txt"
cp $packaging/copyright "$doc/copyright"
sed -n '3,$p' LICENSE | sed 's/^/ /; s/^ *$/ ./' >"$doc/mit.tmp"
{ sed -n '1p' "$doc/mit.tmp" | sed 's/^ /Copyright: /'; echo "License: Expat"; sed '1,2d' "$doc/mit.tmp"; } >>"$doc/copyright"
unlink "$doc/mit.tmp"
find $tree -type d -exec chmod 755 {} +
find $tree -type f ! -path "$home/$name" -exec chmod 644 {} +

# ---- .deb ---------------------------------------------------------------------------------------

deb=/work/deb
cp -a $tree $deb
mkdir $deb/DEBIAN
printf '%s (%s) unstable; urgency=medium\n\n  * Built from commit %s.\n\n -- %s  %s\n' \
    $name "$debian" "$COMMIT" "$(sed -n 's/^Maintainer: //p' $packaging/control)" \
    "$(date -u -R -d "@$SOURCE_DATE_EPOCH")" | gzip -9n >$deb/usr/share/doc/$name/changelog.gz
gzip -9n $deb/usr/share/doc/$name/licenses/rust-crates.txt
sed -e "s/@VERSION@/$debian/" -e "s/@SIZE@/$(du -k -s --apparent-size $deb/usr | cut -f1)/" \
    $packaging/control >$deb/DEBIAN/control
(cd $deb && find usr -type f -print0 | sort -z | xargs -0 md5sum) >$deb/DEBIAN/md5sums
find $deb -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
dpkg-deb --root-owner-group -Zxz --build $deb "/dist/${name}_${debian}_amd64.deb"

# ---- AppImage -----------------------------------------------------------------------------------

app=/work/AppDir
cp -a $tree $app
install -m 755 $packaging/AppRun $app/AppRun
ln -s usr/share/applications/$name.desktop $app/$name.desktop
ln -s usr/share/icons/hicolor/256x256/apps/$name.png $app/$name.png
ln -s $name.png $app/.DirIcon
# These are opened while the program runs, and are not on every system. AppRun takes them when they
# are missing. The libraries for OpenGL, Wayland and X11 themselves have to be those of the system.
libraries=$app/usr/lib/$name/system
mkdir "$libraries"
for package in libxkbcommon0 libxkbcommon-x11-0 libxcb-xkb1 libxcursor1 libxi6 libxrandr2 libxrender1 libxfixes3; do
    dpkg -L $package | grep '/lib.*\.so\.[0-9]*$' | while read -r file; do
        install -D -m 644 "$file" "$libraries/$(basename "$file")/$(basename "$file")"
    done
    install -D -m 644 /usr/share/doc/$package/copyright $app/usr/share/doc/$name/licenses/$package.txt
done
find $app -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
(cd /work && ARCH=x86_64 VERSION="$debian" APPIMAGE_EXTRACT_AND_RUN=1 \
    $download/appimagetool --no-appstream --runtime-file $download/runtime $app "/dist/BondSmith-egui-$debian-x86_64.AppImage")
