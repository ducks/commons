{ pkgs }:
(import ./package.nix { inherit pkgs; application = "commons-collaboration"; }).overrideAttrs (old: {
  pname = "commons-remote-tests";
  nativeBuildInputs = (old.nativeBuildInputs or []) ++ [ pkgs.python3 ];
  buildPhase = ''
    runHook preBuild
    cargo test --offline --locked --release -p commons-collaboration --lib --no-run --message-format=json > test-artifacts.json
    runHook postBuild
  '';
  doCheck = false;
  installPhase = ''
    mkdir -p "$out/bin"
    python3 - "$out/bin/commons-remote-tests" <<'PY'
import json, shutil, sys
artifacts = [json.loads(line) for line in open("test-artifacts.json")]
tests = [item["executable"] for item in artifacts if item.get("reason") == "compiler-artifact" and item.get("executable") and item["profile"]["test"] and item["target"]["kind"] == ["lib"]]
assert len(tests) == 1, tests
shutil.copy2(tests[0], sys.argv[1])
PY
  '';
})
