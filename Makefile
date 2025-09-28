SHELL := /bin/bash

# Flatpak settings
APP_ID           := xyz.issek.Reproman
RUNTIME          := org.freedesktop.Platform
SDK              := org.freedesktop.Sdk
RUNTIME_VERSION  := 25.08
RUST_EXTENSION   := org.freedesktop.Sdk.Extension.rust-stable

# Paths/files
MANIFEST   := flatpak/xyz.issek.Reproman.json
BUILD_DIR  := build-dir
REPO_DIR   := repo
BUNDLE     := reproman.flatpak

.PHONY: help setup build run install run-installed uninstall export bundle clean distclean gen-sources cargo-build cargo-build-release

help:
	@echo "Targets:"
	@echo "  setup          Install runtimes + add Flathub"
	@echo "  build          Build Flatpak in $(BUILD_DIR)"
	@echo "  run            Run app from build dir (no install)"
	@echo "  install        Install the Flatpak (user)"
	@echo "  run-installed  Run installed app"
	@echo "  uninstall      Uninstall the app (user)"
	@echo "  export         Export $(BUILD_DIR) to repo $(REPO_DIR)"
	@echo "  bundle         Create $(BUNDLE) from repo"
	@echo "  cargo-build    Build natively with Cargo (debug)"
	@echo "  cargo-build-release  Build natively with Cargo (release)"
	@echo "  clean          Remove $(BUILD_DIR)"
	@echo "  distclean      Remove build artifacts + repo + bundle"

setup:
	flatpak remote-add --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
	flatpak install --user -y flathub \
		$(RUNTIME)//$(RUNTIME_VERSION) \
		$(SDK)//$(RUNTIME_VERSION) \
		$(RUST_EXTENSION)//$(RUNTIME_VERSION)

build:
	flatpak-builder --user --force-clean $(BUILD_DIR) $(MANIFEST)

run:
	flatpak-builder --run $(BUILD_DIR) $(MANIFEST) reproman

install:
	flatpak-builder --user --install --force-clean $(BUILD_DIR) $(MANIFEST)

run-installed:
	flatpak run $(APP_ID)

uninstall:
	flatpak uninstall --user -y $(APP_ID) || true

export:
	flatpak build-export $(REPO_DIR) $(BUILD_DIR)

bundle: export
	flatpak build-bundle $(REPO_DIR) $(BUNDLE) $(APP_ID)
	@echo "Bundle written to $(BUNDLE)"

cargo-build:
	cargo build -p profile_app

cargo-build-release:
	cargo build --release -p profile_app

clean:
	rm -rf $(BUILD_DIR)

distclean: clean
	rm -rf $(REPO_DIR) $(BUNDLE)
