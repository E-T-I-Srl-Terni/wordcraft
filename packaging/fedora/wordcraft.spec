# Fedora package for the WordCraft fork at https://github.com/E-T-I-Srl-Terni/wordcraft.
# Follows the .deb/.rpm recipe in packaging/linux (nfpm.yaml): the same binaries, desktop file,
# MIME types, AppStream metadata and icons.
#
# Build (from a checkout, with a cargo at least as new as the workspace's rust-version):
#   git archive --format=tar.gz --prefix=wordcraft-0.21.0/ HEAD \
#     -o ~/rpmbuild/SOURCES/wordcraft-0.21.0.tar.gz
#   rpmbuild -bb packaging/fedora/wordcraft.spec
#
# The build bakes the commit and date into the binaries through the WORDCRAFT_BUILD_SHA and
# WORDCRAFT_BUILD_DATE environment variables, as packaging/env.sh does for the other formats;
# set them (or leave them out, and the build says "dev").

%global debug_package %{nil}

Name:           wordcraft
# The version lives in [workspace.package] of the root Cargo.toml (see `cargo xtask version`).
Version:        0.21.0
Release:        1%{?dist}
Summary:        Open-source, native word processor that works the way Word users expect

License:        MIT OR Apache-2.0
URL:            https://github.com/E-T-I-Srl-Terni/wordcraft
Source0:        %{name}-%{version}.tar.gz

# The binaries link glibc and libgcc_s directly; the windowing (X11/Wayland, xkbcommon) and GPU
# (Vulkan, EGL) libraries are loaded at runtime, so they are requires rather than automatic ones.
Requires:       libxkbcommon
Requires:       (vulkan-loader or mesa-libEGL)

BuildRequires:  cargo
BuildRequires:  gcc-c++
BuildRequires:  git

%description
Open-source, native word processor that works the way Word users expect.
The ribbon, styles, tables, track changes, references and mail merge; reads
and writes .docx, opens .odt, .rtf, .html, .md and .txt, and exports PDF.
Includes wordcraft-cli, a headless converter and command runner.

On a desktop with a notification service, the AI Assistant announces its
finished turns; the assistant can answer from the Claude API or from a
local model server (llama.cpp's llama-server, or any OpenAI-compatible
chat-completions server), with or without an API key.

%prep
%setup -q

%build
cargo build --release --locked -p wordcraft -p wordcraft-cli

%install
# cargo's target directory: the default `target`, or CARGO_TARGET_DIR when the build host sets
# one (a container build may keep its artifacts between runs outside the build directory).
: "${CARGO_TARGET_DIR:=target}"
install -Dm755 -T "$CARGO_TARGET_DIR/release/wordcraft" %{buildroot}%{_bindir}/wordcraft
install -Dm755 -T "$CARGO_TARGET_DIR/release/wordcraft-cli" %{buildroot}%{_bindir}/wordcraft-cli
# As packaging/linux/package.sh does: the release binaries carry their symbol tables, and
# debuginfo extraction is switched off at the top of this spec. ( rpm 6's parser misreads a
# percent-directive written inside a comment, so none is written here. )
strip --strip-unneeded %{buildroot}%{_bindir}/wordcraft %{buildroot}%{_bindir}/wordcraft-cli

install -Dm644 -T packaging/linux/ai.storyteller.wordcraft.desktop \
    %{buildroot}%{_datadir}/applications/ai.storyteller.wordcraft.desktop
install -Dm644 -T packaging/linux/ai.storyteller.wordcraft.mime.xml \
    %{buildroot}%{_datadir}/mime/packages/ai.storyteller.wordcraft.xml
sed -e "s/@VERSION@/%{version}/g" -e "s/@DATE@/$(date -u +%Y-%m-%d)/" \
    packaging/linux/ai.storyteller.wordcraft.metainfo.xml.in \
    > ai.storyteller.wordcraft.metainfo.xml
install -Dm644 -T ai.storyteller.wordcraft.metainfo.xml \
    %{buildroot}%{_datadir}/metainfo/ai.storyteller.wordcraft.metainfo.xml
mkdir -p %{buildroot}%{_datadir}/icons
cp -R assets/app-icon/hicolor %{buildroot}%{_datadir}/icons/

%files
%license LICENSE-MIT LICENSE-APACHE
%doc README.md NOTICE ATTRIBUTION.md
%{_bindir}/wordcraft
%{_bindir}/wordcraft-cli
%{_datadir}/applications/ai.storyteller.wordcraft.desktop
%{_datadir}/mime/packages/ai.storyteller.wordcraft.xml
%{_datadir}/metainfo/ai.storyteller.wordcraft.metainfo.xml
# The hicolor directory itself belongs to hicolor-icon-theme; only the app's icons are owned.
%{_datadir}/icons/hicolor/*/apps/ai.storyteller.wordcraft.*

# The caches the desktop, MIME and icon files land in, refreshed where the tools are there.
%post
command -v update-desktop-database >/dev/null && update-desktop-database -q %{_datadir}/applications || :
command -v update-mime-database >/dev/null && update-mime-database -q %{_datadir}/mime || :
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q %{_datadir}/icons/hicolor || :

%postun
command -v update-desktop-database >/dev/null && update-desktop-database -q %{_datadir}/applications || :
command -v update-mime-database >/dev/null && update-mime-database -q %{_datadir}/mime || :
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q %{_datadir}/icons/hicolor || :

%changelog
* Tue Dec 15 2026 Tiziano Bacocco <tizbac2@gmail.com> - 0.21.0-1
- Initial package of the E-T-I Srl Terni fork: the AI Assistant pane (Claude API
  and local model servers) and desktop notifications when a turn ends.
