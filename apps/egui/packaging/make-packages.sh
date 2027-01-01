#!/bin/sh
# make-packages.sh: the .deb and the AppImage of BondSmith's window in egui, in dist/.
#
# Usage: apps/egui/packaging/make-packages.sh
#
# Needs Docker. The commit that is checked out is built, not what is changed and not committed.
# All that is built or downloaded stays in target/packaging and dist, which git ignores.
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
root=$(CDPATH= cd -- "$here/../../.." && pwd)
work="$root/target/packaging"
mkdir -p "$work/cargo" "$work/target" "$work/download" "$work/home" "$root/dist"

if [ -n "$(git -C "$root" status --porcelain --untracked-files=no)" ]; then
    echo "make-packages: there are changes that are not committed; they are left out" >&2
fi
rm -rf "${work:?}/src"
mkdir "$work/src"
git -C "$root" archive HEAD | tar x -C "$work/src"

docker build -q -t bondsmith-egui-packages - <"$here/Dockerfile" >/dev/null
docker run --rm --user "$(id -u):$(id -g)" \
    -e HOME=/work/home -e CARGO_HOME=/work/cargo -e CARGO_TARGET_DIR=/work/target \
    -e COMMIT="$(git -C "$root" rev-parse --short=8 HEAD)" \
    -e COUNT="$(git -C "$root" rev-list --count HEAD)" \
    -e SOURCE_DATE_EPOCH="$(git -C "$root" log -1 --format=%ct)" \
    -v "$work:/work" -v "$root/dist:/dist" -w /work/src \
    bondsmith-egui-packages sh apps/egui/packaging/in-docker.sh
ls -l "$root"/dist/*egui*
