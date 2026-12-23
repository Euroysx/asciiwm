PREFIX ?= /usr/local
BINDIR = $(PREFIX)/bin
DATADIR = $(PREFIX)/share
LIBDIR = $(PREFIX)/lib
SYSCONFDIR ?= /etc

.PHONY: build install uninstall

TARGET_DIR = $(or $(CARGO_TARGET_DIR),target)

build:
	cargo build --release

install:
	install -Dm755 $(TARGET_DIR)/release/asciiwm $(DESTDIR)$(BINDIR)/asciiwm
	install -Dm755 resources/asciiwm-session $(DESTDIR)$(BINDIR)/asciiwm-session
	install -Dm644 resources/asciiwm.desktop $(DESTDIR)$(DATADIR)/wayland-sessions/asciiwm.desktop
	install -Dm644 resources/asciiwm-portals.conf $(DESTDIR)$(DATADIR)/xdg-desktop-portal/asciiwm-portals.conf
	install -Dm644 resources/asciiwm.service $(DESTDIR)$(LIBDIR)/systemd/user/asciiwm.service
	install -Dm644 resources/asciiwm-shutdown.target $(DESTDIR)$(LIBDIR)/systemd/user/asciiwm-shutdown.target
	rm -f $(DESTDIR)$(SYSCONFDIR)/asciiwm/config.toml
	install -Dm644 config.reference.toml $(DESTDIR)$(SYSCONFDIR)/asciiwm/config.reference.toml
	for f in extras/wallpapers/*.glsl extras/wallpapers/*/*.glsl; do \
		[ -e "$$f" ] || continue; \
		rel=$${f#extras/wallpapers/}; \
		install -Dm644 "$$f" "$(DESTDIR)$(DATADIR)/asciiwm/wallpapers/$$rel"; \
	done

uninstall:
	rm -f $(DESTDIR)$(BINDIR)/asciiwm
	rm -f $(DESTDIR)$(BINDIR)/asciiwm-session
	rm -f $(DESTDIR)$(DATADIR)/wayland-sessions/asciiwm.desktop
	rm -f $(DESTDIR)$(DATADIR)/xdg-desktop-portal/asciiwm-portals.conf
	rm -f $(DESTDIR)$(LIBDIR)/systemd/user/asciiwm.service
	rm -f $(DESTDIR)$(LIBDIR)/systemd/user/asciiwm-shutdown.target
	rm -rf $(DESTDIR)$(DATADIR)/asciiwm
	rm -rf $(DESTDIR)$(SYSCONFDIR)/asciiwm
