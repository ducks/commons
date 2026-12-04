{ pkgs, names }:
# Disposable fixture credentials. Never use these keys for a deployed community.
pkgs.runCommand "commons-fixture-tls" { nativeBuildInputs = [ pkgs.openssl ]; } ''
  mkdir -p $out
  openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -keyout ca-key.pem -out $out/ca.pem -subj /CN=CommonsFixtureCA -addext basicConstraints=critical,CA:TRUE
  openssl req -newkey rsa:2048 -nodes -keyout $out/key.pem -out server.csr -subj /CN=${builtins.head names}
  printf 'basicConstraints=critical,CA:FALSE\nsubjectAltName=${pkgs.lib.concatMapStringsSep "," (name: "DNS:${name}") names}\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n' > server.ext
  openssl x509 -req -in server.csr -CA $out/ca.pem -CAkey ca-key.pem -CAcreateserial -out $out/cert.pem -days 3650 -extfile server.ext
''
