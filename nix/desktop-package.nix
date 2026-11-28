{ pkgs }:
let
  frontend = pkgs.buildNpmPackage {
    pname = "commons-desktop-ui"; version = "20261126";
    src = pkgs.lib.fileset.toSource {
      root = ../applications/desktop;
      fileset = pkgs.lib.fileset.unions [ ../applications/desktop/package.json ../applications/desktop/package-lock.json ../applications/desktop/index.html ../applications/desktop/vite.config.ts ../applications/desktop/tsconfig.json (pkgs.lib.fileset.fileFilter (file: !(pkgs.lib.hasSuffix ".test.ts" file.name)) ../applications/desktop/src) ];
    };
    npmDeps = pkgs.importNpmLock { npmRoot = ../applications/desktop; };
    npmConfigHook = pkgs.importNpmLock.npmConfigHook;
    installPhase = "cp -r dist $out";
  };
  desktop = ../applications/desktop/src-tauri;
in pkgs.rustPlatform.buildRustPackage {
  pname = "commons-desktop"; version = "20261126";
  src = pkgs.lib.fileset.toSource {
    root = ../.;
    fileset = pkgs.lib.fileset.unions [
      (desktop + /Cargo.toml) (desktop + /Cargo.lock) (desktop + /build.rs)
      (desktop + /tauri.conf.json) (desktop + /capabilities) (desktop + /src) (desktop + /icons)
      ../crates/collaboration-api
    ];
  };
  cargoRoot = "applications/desktop/src-tauri";
  buildAndTestSubdir = "applications/desktop/src-tauri";
  cargoLock.lockFile = desktop + /Cargo.lock;
  nativeBuildInputs = with pkgs; [ pkg-config wrapGAppsHook3 copyDesktopItems ];
  buildInputs = with pkgs; [ gtk3 webkitgtk_4_1 libsoup_3 librsvg openssl ];
  preBuild = ''
    mkdir -p applications/desktop/dist
    cp -r ${frontend}/. applications/desktop/dist/
  '';
  desktopItems = [ (pkgs.makeDesktopItem {
    name = "commons"; desktopName = "Commons";
    exec = "commons-desktop"; icon = "org.commons.Desktop";
    comment = "Chat and discussions on your Linux workspace";
    categories = [ "Network" "Chat" ];
  }) ];
  postInstall = ''
    install -Dm644 ${desktop + /icons/icon.svg} $out/share/icons/hicolor/scalable/apps/org.commons.Desktop.svg
  '';
  meta.mainProgram = "commons-desktop";
}
