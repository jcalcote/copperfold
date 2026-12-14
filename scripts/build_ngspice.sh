#!/usr/bin/env bash
# Build a private batch solver, without optional model libraries or a GUI.
# From the repository root: bash scripts/build_ngspice.sh target/solver
set -euo pipefail
dest=${1:?specify a fresh solver directory}
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp "$0" "$dest/build_ngspice.sh"
cd "$work"
archive=ngspice_47+ds.orig.tar.gz
curl -fsSL --retry 3 "https://deb.debian.org/debian/pool/main/n/ngspice/$archive" -o "$archive"
hash=004b2f7af4c862ed56a89a353e87889b58c21a5a56d13f45a9138d681c3f5dad
if command -v sha256sum >/dev/null; then
    echo "$hash  $archive" | sha256sum -c -
else
    echo "$hash  $archive" | shasum -a 256 -c -
fi
tar xzf "$archive" --strip-components=1
# ngspice 47 references an XSPICE-only enum in its non-XSPICE fallback.
# The corresponding option is already excluded in that configuration.
sed '253,256d' src/spicelib/analysis/cktsopt.c > fixed.c
mv fixed.c src/spicelib/analysis/cktsopt.c
autoreconf -fi
suffix=
case "$(uname -s)" in
    MINGW*|MSYS*)
        suffix=.exe
        # Libtool consumes -static for its own libraries. -all-static also
        # links the MinGW runtime (including winpthreads) into ngspice.exe.
        ;;
esac
./configure --without-x --without-readline --without-editline --disable-xspice \
    --disable-cider --disable-osdi --disable-klu --without-fftw3 --disable-openmp
if [[ "$suffix" == .exe ]]; then
    make -j8 -C src ngspice_LDFLAGS=-all-static
    objdump -p src/ngspice.exe | grep 'DLL Name:'
else
    make -j8 -C src
fi
cp "src/ngspice$suffix" COPYING "$archive" "$dest/"
echo 'ngspice 47 batch executable. Source and build script included. See COPYING for notices and licenses. Copperfold omits the unavailable RSHUNT fallback in the non-XSPICE build.' > "$dest/README.txt"
sed -n '34,48p' src/maths/sparse/spalloc.c >> "$dest/README.txt"
"$dest/ngspice$suffix" --version
