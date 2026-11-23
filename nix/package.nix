{ pkgs }:
pkgs.rustPlatform.buildRustPackage {
  pname = "commons-documents";
  version = "20261123";
  src = pkgs.lib.fileset.toSource {
    root = ../.;
    fileset = pkgs.lib.fileset.unions [ ../Cargo.toml ../Cargo.lock ../applications ];
  };
  cargoLock.lockFile = ../Cargo.lock;
}
