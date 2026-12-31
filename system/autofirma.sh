#!/bin/sh
# AutoFirma looks for your certificates in ~/.mozilla only, and a new Firefox keeps them in
# ~/.config/mozilla. The installer leaves this in /usr/local/bin, before the one of the
# package, to tell it where they are.
profiles="${XDG_CONFIG_HOME:-$HOME/.config}/mozilla/firefox/profiles.ini"
if [ ! -e "$HOME/.mozilla/firefox/profiles.ini" ] && [ -e "$profiles" ]; then
  exec env es.gob.afirma.keystores.mozilla.UseEnvironmentVariables=true AFIRMA_NSS_PROFILES_INI="$profiles" "${DRG_AUTOFIRMA:-/usr/bin/autofirma}" "$@"
fi
exec "${DRG_AUTOFIRMA:-/usr/bin/autofirma}" "$@"
