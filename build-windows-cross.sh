#!/bin/sh
# Cross-compiles Windows 7+ executables from Linux (how the release .exe files were made).
# Uses the tier-3 targets x86_64/i686-win7-windows-gnu with -Zbuild-std, so it needs:
#   - the rust-src component (rustup component add rust-src)
#   - mingw-w64 (posix threads variant), e.g. Debian/Ubuntu: gcc-mingw-w64 g++-mingw-w64
#   - cmake
set -e
cd "$(dirname "$0")"
export RUSTC_BOOTSTRAP=1
mkdir -p dist
for ARCH in x86_64 i686; do
  T=$ARCH-win7-windows-gnu
  TU=$(echo $T | tr 'a-z-' 'A-Z_'); TL=$(echo $T | tr '-' '_')
  export CC_$TL=$ARCH-w64-mingw32-gcc-posix CXX_$TL=$ARCH-w64-mingw32-g++-posix AR_$TL=$ARCH-w64-mingw32-ar
  export CARGO_TARGET_${TU}_LINKER=$ARCH-w64-mingw32-gcc-posix
  export CARGO_TARGET_${TU}_RUSTFLAGS="-C link-arg=-static -C link-arg=-static-libgcc -C link-arg=-static-libstdc++"
  cargo build --release --target $T -Zbuild-std=std,panic_abort
done
cp target/x86_64-win7-windows-gnu/release/grayscalenote.exe dist/GrayscaleNote-x64.exe
cp target/i686-win7-windows-gnu/release/grayscalenote.exe dist/GrayscaleNote-x86.exe
echo "dist/GrayscaleNote-x64.exe and dist/GrayscaleNote-x86.exe"
