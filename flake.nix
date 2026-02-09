# The prebuilt Linux release, patched for Nix: `nix run github:JashanSingla/tavrynecode`.
# To move to a newer release, change `version` and `hash` (the SRI form of the
# tarball's SHA-256, which GitHub lists as the asset digest).
{
  description = "Tavryne Code, a native code editor (prebuilt release)";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      pkgs = nixpkgs.legacyPackages.x86_64-linux;
      version = "0.0.1-pre.17";
    in
    {
      packages.x86_64-linux.default = pkgs.stdenv.mkDerivation {
        pname = "tavrynecode";
        inherit version;

        src = pkgs.fetchurl {
          url = "https://github.com/JashanSingla/tavrynecode/releases/download/v${version}/Tavryne Code-v${version}-linux-x64.tar.gz";
          hash = "sha256-K3muJKUtvPmX52mlb7De2tpwaejg5tjYug3RsOOODto=";
        };

        nativeBuildInputs = [ pkgs.autoPatchelfHook ];
        buildInputs = [ pkgs.libxkbcommon pkgs.libxcb pkgs.stdenv.cc.cc.lib ];
        # dlopen()ed at runtime, so they go on the RUNPATH instead of LD_LIBRARY_PATH,
        # which would leak into the integrated terminal.
        runtimeDependencies = [ pkgs.vulkan-loader pkgs.wayland pkgs.libGL ];

        installPhase = ''
          runHook preInstall
          install -Dm755 tavrynecode $out/bin/tavrynecode
          install -Dm644 tavrynecode.desktop $out/share/applications/tavrynecode.desktop
          install -Dm644 tavrynecode.png $out/share/icons/hicolor/512x512/apps/tavrynecode.png
          runHook postInstall
        '';

        meta = {
          description = "Native code editor with an AI agent panel";
          homepage = "https://github.com/JashanSingla/tavrynecode";
          license = pkgs.lib.licenses.gpl3Plus;
          platforms = [ "x86_64-linux" ];
          sourceProvenance = [ pkgs.lib.sourceTypes.binaryNativeCode ];
          mainProgram = "tavrynecode";
        };
      };
    };
}
