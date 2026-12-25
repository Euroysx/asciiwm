{ lib, stdenv, fetchurl, cargo, rustc, pkg-config, wayland-scanner, libarchive, patchelf, gobject-introspection
, bash, cairo, dbus, dejavu_fonts, fontconfig, foot, fuzzel, gdk-pixbuf, glib, graphene, grim, gtk4, gtk4-layer-shell, harfbuzz, json_c
, libdisplay-info, libGL, libgbm, libinput, libnotify, libxkbcommon, linux-pam, pango, procps, python3, seatd, systemd, udev, util-linux
, coreutils, findutils, gnugrep, gnused, diffutils, gawk, wayland, wayland-protocols, wl-clipboard, xwayland, xwayland-satellite }:

let
  python = python3.withPackages (p: [ p.pygobject3 p.pycairo ]);
  cargoToml = builtins.fromTOML (builtins.readFile ../compositor/Cargo.toml);
  # Loaded by name while it runs, so the linker does not know about them.
  byName = lib.makeLibraryPath [ libGL wayland libxkbcommon libgbm ];
  programs = lib.makeBinPath [
    bash coreutils findutils gnugrep gnused diffutils gawk util-linux procps python dbus fontconfig
    foot fuzzel grim libnotify systemd wl-clipboard xwayland xwayland-satellite
  ];
in
stdenv.mkDerivation (self: {
  pname = "asciiwm";
  inherit (cargoToml.package) version;
  src = lib.cleanSourceWith {
    src = ../.;
    filter = path: _: !(builtins.elem (baseNameOf path) [ "media" "web" ".git" "target" "result" "packaging" ".github" ]);
  };
  # The Rust libraries, pinned by Cargo.lock and packed by the project.
  libraries = fetchurl {
    url = "https://github.com/Euroysx/asciiwm/releases/download/libraries-1/asciiwm-vendor.tar.xz";
    sha256 = "0250f82eebb0ab16c76046a3186519fd5dd909a68740d1926067383c01e1eff1";
  };

  nativeBuildInputs = [ cargo rustc pkg-config wayland-scanner libarchive patchelf gobject-introspection ];
  buildInputs = [
    bash python cairo gdk-pixbuf glib graphene gtk4 gtk4-layer-shell harfbuzz json_c libdisplay-info libGL libgbm libinput
    libxkbcommon linux-pam pango seatd udev wayland wayland-protocols
  ];

  postPatch = ''
    cd compositor
    bsdtar -xf $libraries
    cp -a vendor/smithay fixed-smithay
    cp -a vendor/winit-wayland fixed-winit-wayland
    chmod -R u+w fixed-*
    patch -d fixed-smithay -Np1 -i "$PWD/../build/pointer-enter.patch"
    patch -d fixed-winit-wayland -Np1 -i "$PWD/../build/host-link.patch"
    cd ..
    patchShebangs lib install.sh
  '';

  # The same settings as setup.sh, which the project's tests cover.
  env = {
    CARGO_PROFILE_RELEASE_LTO = "false";
    CARGO_PROFILE_RELEASE_OPT_LEVEL = "2";
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "16";
    CARGO_PROFILE_RELEASE_DEBUG = "0";
  };
  buildPhase = ''
    runHook preBuild
    export CARGO_HOME=$TMPDIR/cargo
    (cd compositor && cargo --config "paths=['fixed-smithay','fixed-winit-wayland']" build --release --frozen -j $NIX_BUILD_CORES)
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    lib/stage.sh "$PWD/stage" compositor/target/release/asciiwm
    mkdir -p $out
    cp -a stage/usr/. $out/
    share=$out/lib/asciiwm
    # There is no /usr here. The user's folder gets these files too, with the same places in them.
    grep -rlE '/usr/bin/(python3|dbus-daemon)|libgtk4-layer-shell\.so\.0' $share --include='*' -I | while read -r f; do
      sed -i -e 's|/usr/bin/python3|${python}/bin/python3|g' -e 's|/usr/bin/dbus-daemon|${dbus}/bin/dbus-daemon|g' \
        -e 's|\([^/]\)libgtk4-layer-shell\.so\.0|\1${lib.getLib gtk4-layer-shell}/lib/libgtk4-layer-shell.so.0|g' "$f"
    done
    sed -i 's|/usr/bin/asciiwm|asciiwm|' $out/share/applications/asciiwm.desktop $out/share/wayland-sessions/asciiwm.desktop
    cat > $share/env.sh <<ENV
    case ":\$PATH:" in *":${python}/bin:"*) ;; *) export PATH="${programs}:\$PATH" ;; esac
    export GI_TYPELIB_PATH="$GI_TYPELIB_PATH\''${GI_TYPELIB_PATH:+:\$GI_TYPELIB_PATH}"
    ENV
    install -Dm644 -t $out/share/licenses/asciiwm NOTICE LICENSE
    runHook postInstall
  '';
  postFixup = ''
    patchelf --add-rpath "${byName}" $out/lib/asciiwm/prebuilt/asciiwm
  '';

  doInstallCheck = true;
  installCheckPhase = ''
    $out/lib/asciiwm/prebuilt/asciiwm --config config/asciiwm.toml --check-config
    if grep -rn '/usr/bin/python3' $out/lib/asciiwm -I; then exit 1; fi
  '';

  passthru = {
    providedSessions = [ "asciiwm" ];
    fonts = [ dejavu_fonts ];
  };
  meta = {
    description = "Infinite canvas Wayland compositor drawn in characters, in a window or as the window manager";
    homepage = "https://github.com/Euroysx/asciiwm";
    license = lib.licenses.gpl3Plus;
    mainProgram = "asciiwm";
    platforms = [ "x86_64-linux" "aarch64-linux" ];
  };
})
