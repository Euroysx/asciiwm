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
	install -Dm755 $(TARGET_DIR)/release/infinitecastlevm $(DESTDIR)$(BINDIR)/infinitecastlevm
	install -Dm755 resources/infinitecastlevm-session $(DESTDIR)$(BINDIR)/infinitecastlevm-session
	install -Dm644 resources/infinitecastlevm.desktop $(DESTDIR)$(DATADIR)/wayland-sessions/infinitecastlevm.desktop
	install -Dm644 resources/infinitecastlevm-portals.conf $(DESTDIR)$(DATADIR)/xdg-desktop-portal/infinitecastlevm-portals.conf
	install -Dm644 resources/infinitecastlevm.service $(DESTDIR)$(LIBDIR)/systemd/user/infinitecastlevm.service
	install -Dm644 resources/infinitecastlevm-shutdown.target $(DESTDIR)$(LIBDIR)/systemd/user/infinitecastlevm-shutdown.target
	rm -f $(DESTDIR)$(SYSCONFDIR)/infinitecastlevm/config.toml
	install -Dm644 config.reference.toml $(DESTDIR)$(SYSCONFDIR)/infinitecastlevm/config.reference.toml
	for f in extras/wallpapers/*.glsl extras/wallpapers/*/*.glsl; do \
		[ -e "$$f" ] || continue; \
		rel=$${f#extras/wallpapers/}; \
		install -Dm644 "$$f" "$(DESTDIR)$(DATADIR)/infinitecastlevm/wallpapers/$$rel"; \
	done

uninstall:
	rm -f $(DESTDIR)$(BINDIR)/infinitecastlevm
	rm -f $(DESTDIR)$(BINDIR)/infinitecastlevm-session
	rm -f $(DESTDIR)$(DATADIR)/wayland-sessions/infinitecastlevm.desktop
	rm -f $(DESTDIR)$(DATADIR)/xdg-desktop-portal/infinitecastlevm-portals.conf
	rm -f $(DESTDIR)$(LIBDIR)/systemd/user/infinitecastlevm.service
	rm -f $(DESTDIR)$(LIBDIR)/systemd/user/infinitecastlevm-shutdown.target
	rm -rf $(DESTDIR)$(DATADIR)/infinitecastlevm
	rm -rf $(DESTDIR)$(SYSCONFDIR)/infinitecastlevm
