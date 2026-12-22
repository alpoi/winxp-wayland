PREFIX ?= /usr/local
DESTDIR ?=
SHARE := $(DESTDIR)$(PREFIX)/share
CARGO ?= cargo
PROFILE ?= release
# cargo's "dev" profile builds into target/debug
BINDIR ?= target/$(if $(filter dev,$(PROFILE)),debug,$(PROFILE))

.PHONY: all shell buttons install install-bin install-data uninstall stage clean

all: shell

shell:
	$(CARGO) build --profile $(PROFILE) -p winxp-shell

buttons:
	tools/gen-titlebar-buttons.py

install: shell install-bin install-data

install-bin:
	install -Dm755 $(BINDIR)/winxp-shell $(DESTDIR)$(PREFIX)/bin/winxp-shell
	install -Dm755 $(BINDIR)/winxp-xembed $(DESTDIR)$(PREFIX)/bin/winxp-xembed

install-data:
	install -Dm755 session/winxp-session $(DESTDIR)$(PREFIX)/bin/winxp-session
	install -Dm644 session/winxp.desktop $(SHARE)/wayland-sessions/winxp.desktop
	install -Dm644 session/winxp-session.target $(DESTDIR)$(PREFIX)/lib/systemd/user/winxp-session.target
	install -d $(SHARE)/winxp/labwc $(SHARE)/themes $(SHARE)/sounds
	install -m644 compositor/labwc/rc.xml compositor/labwc/menu.xml \
		compositor/labwc/autostart compositor/labwc/shutdown compositor/labwc/environment \
		$(SHARE)/winxp/labwc/
	cp -r themes/labwc/. themes/gtk/. $(SHARE)/themes/
	cp -r sounds/winxp $(SHARE)/sounds/
	cp -r session/xdg $(SHARE)/winxp/
	install -Dm644 session/dconf/winxp $(SHARE)/winxp/dconf/winxp

# Install a debug build into build/stage, which the test VM runs (dev/vm/ctl reload).
# Extracted XP assets are never installed: winxp-session reads them from $$WINXP_ASSETS.
stage:
	$(MAKE) install DESTDIR=$(CURDIR)/build/stage PREFIX=/usr PROFILE=dev

uninstall:
	rm -f $(DESTDIR)$(PREFIX)/bin/winxp-shell $(DESTDIR)$(PREFIX)/bin/winxp-xembed \
		$(DESTDIR)$(PREFIX)/bin/winxp-session
	rm -f $(SHARE)/wayland-sessions/winxp.desktop
	rm -f $(DESTDIR)$(PREFIX)/lib/systemd/user/winxp-session.target
	rm -rf $(SHARE)/winxp $(SHARE)/themes/Luna-Blue $(SHARE)/sounds/winxp

clean:
	$(CARGO) clean
	rm -rf build
