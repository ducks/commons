{ pkgs, application ? "commons-documents" }:
pkgs.rustPlatform.buildRustPackage {
  pname = application;
  version = "20261123";
  src = pkgs.lib.fileset.toSource {
    root = ../.;
    fileset = pkgs.lib.fileset.unions [ ../Cargo.toml ../Cargo.lock ../applications/documents ../applications/collaboration ../crates ];
  };
  cargoLock.lockFile = ../Cargo.lock;
  cargoBuildFlags = [ "-p" application ];
  cargoTestFlags = [ "-p" application ];
}
