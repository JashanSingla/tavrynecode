# The prebuilt Linux release, patched for Nix: `nix run github:MuaraAI/FluxCode`.
# To move to a newer release, change `version` and `hash` (the SRI form of the
# tarball's SHA-256, which GitHub lists as the asset digest).
{
  description = "FluxCode, a native code editor (prebuilt release)";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      pkgs = nixpkgs.legacyPackages.x86_64-linux;
      version = "0.0.1-pre.17";
    in
    {
      packages.x86_64-linux.default = pkgs.stdenv.mkDerivation {
        pname = "fluxcode";
        inherit version;

        src = pkgs.fetchurl {
          url = "https://github.com/MuaraAI/FluxCode/releases/download/v${version}/FluxCode-v${version}-linux-x64.tar.gz";
          hash = "sha256-K3muJKUtvPmX52mlb7De2tpwaejg5tjYug3RsOOODto=";
        };

        nativeBuildInputs = [ pkgs.autoPatchelfHook ];
        buildInputs = [ pkgs.libxkbcommon pkgs.libxcb pkgs.stdenv.cc.cc.lib ];
        # dlopen()ed at runtime, so they go on the RUNPATH instead of LD_LIBRARY_PATH,
        # which would leak into the integrated terminal.
        runtimeDependencies = [ pkgs.vulkan-loader pkgs.wayland pkgs.libGL ];

        installPhase = ''
          runHook preInstall
          install -Dm755 fluxcode $out/bin/fluxcode
          install -Dm644 fluxcode.desktop $out/share/applications/fluxcode.desktop
          install -Dm644 fluxcode.png $out/share/icons/hicolor/512x512/apps/fluxcode.png
          runHook postInstall
        '';

        meta = {
          description = "Native code editor with an AI agent panel";
          homepage = "https://github.com/MuaraAI/FluxCode";
          license = pkgs.lib.licenses.gpl3Plus;
          platforms = [ "x86_64-linux" ];
          sourceProvenance = [ pkgs.lib.sourceTypes.binaryNativeCode ];
          mainProgram = "fluxcode";
        };
      };
    };
}
