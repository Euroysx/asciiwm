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
	install -Dm755 $(TARGET_DIR)/release/infinitycastlewm $(DESTDIR)$(BINDIR)/infinitycastlewm
	install -Dm755 resources/infinitycastlewm-session $(DESTDIR)$(BINDIR)/infinitycastlewm-session
	install -Dm644 resources/infinitycastlewm.desktop $(DESTDIR)$(DATADIR)/wayland-sessions/infinitycastlewm.desktop
	install -Dm644 resources/infinitycastlewm-portals.conf $(DESTDIR)$(DATADIR)/xdg-desktop-portal/infinitycastlewm-portals.conf
	install -Dm644 resources/infinitycastlewm.service $(DESTDIR)$(LIBDIR)/systemd/user/infinitycastlewm.service
	install -Dm644 resources/infinitycastlewm-shutdown.target $(DESTDIR)$(LIBDIR)/systemd/user/infinitycastlewm-shutdown.target
	rm -f $(DESTDIR)$(SYSCONFDIR)/infinitycastlewm/config.toml
	install -Dm644 config.reference.toml $(DESTDIR)$(SYSCONFDIR)/infinitycastlewm/config.reference.toml
	for f in extras/wallpapers/*.glsl extras/wallpapers/*/*.glsl; do \
		[ -e "$$f" ] || continue; \
		rel=$${f#extras/wallpapers/}; \
		install -Dm644 "$$f" "$(DESTDIR)$(DATADIR)/infinitycastlewm/wallpapers/$$rel"; \
	done

uninstall:
	rm -f $(DESTDIR)$(BINDIR)/infinitycastlewm
	rm -f $(DESTDIR)$(BINDIR)/infinitycastlewm-session
	rm -f $(DESTDIR)$(DATADIR)/wayland-sessions/infinitycastlewm.desktop
	rm -f $(DESTDIR)$(DATADIR)/xdg-desktop-portal/infinitycastlewm-portals.conf
	rm -f $(DESTDIR)$(LIBDIR)/systemd/user/infinitycastlewm.service
	rm -f $(DESTDIR)$(LIBDIR)/systemd/user/infinitycastlewm-shutdown.target
	rm -rf $(DESTDIR)$(DATADIR)/infinitycastlewm
	rm -rf $(DESTDIR)$(SYSCONFDIR)/infinitycastlewm
