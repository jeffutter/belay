# The crane arguments that `mkTool` and this repository's own checks share.
{ pkgs, src, pname }:
{
  inherit src pname;
  strictDeps = true;
  nativeBuildInputs = [ pkgs.clang ];
  buildInputs = pkgs.lib.optionals pkgs.stdenv.hostPlatform.isDarwin [ pkgs.libiconv ];
}
  // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
  RUSTFLAGS = "-Clinker=clang -Clink-arg=--ld-path=${pkgs.mold}/bin/mold";
}
