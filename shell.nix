{ pkgs ? import <nixpkgs> {} }:
with pkgs;
mkShell {
  nativeBuildInputs = [ pkg-config cmake ];
  buildInputs = [ fontconfig freetype libxkbcommon wayland openssl libxcb libX11 ];
  LD_LIBRARY_PATH = lib.makeLibraryPath [ vulkan-loader libxkbcommon wayland libxcb libX11 libGL ];
}
