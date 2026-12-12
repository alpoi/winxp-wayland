PREFIX ?= /usr/local
DESTDIR ?=
SHARE := $(DESTDIR)$(PREFIX)/share
CARGO ?= cargo
PROFILE ?= release
# cargo's "dev" profile builds into target/debug
BIN ?= target/$(if $(filter dev,$(PROFILE)),debug,$(PROFILE))/winxp-shell

.PHONY: all shell buttons install install-bin install-data uninstall stage clean

all: shell

shell:
	$(CARGO) build --profile $(PROFILE) -p winxp-shell

buttons:
	tools/gen-titlebar-buttons.py

install: shell install-bin install-data

install-bin:
	install -Dm755 $(BIN) $(DESTDIR)$(PREFIX)/bin/winxp-shell

install-data:
	install -Dm755 session/winxp-session $(DESTDIR)$(PREFIX)/bin/winxp-session
	install -Dm644 session/winxp.desktop $(SHARE)/wayland-sessions/winxp.desktop
	install -d $(SHARE)/winxp/labwc $(SHARE)/themes $(SHARE)/sounds
	install -m644 compositor/labwc/rc.xml compositor/labwc/menu.xml \
		compositor/labwc/autostart compositor/labwc/environment $(SHARE)/winxp/labwc/
	cp -r themes/labwc/. $(SHARE)/themes/
	cp -r sounds/winxp $(SHARE)/sounds/
	# Original XP assets from tools/extract-assets, if extracted. They replace the look-alikes.
	if [ -d extracted/share ]; then cp -r extracted/share/. $(SHARE)/; fi

# Install a debug build into build/stage for nested testing (dev/nested.sh)
stage:
	$(MAKE) install DESTDIR=$(CURDIR)/build/stage PREFIX=/usr PROFILE=dev

uninstall:
	rm -f $(DESTDIR)$(PREFIX)/bin/winxp-shell $(DESTDIR)$(PREFIX)/bin/winxp-session
	rm -f $(SHARE)/wayland-sessions/winxp.desktop
	rm -rf $(SHARE)/winxp $(SHARE)/themes/Luna-Blue $(SHARE)/sounds/winxp $(SHARE)/fonts/winxp

clean:
	$(CARGO) clean
	rm -rf build
