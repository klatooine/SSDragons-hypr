#!/usr/bin/env bash
# Signs and publishes a version, which is the only thing the computers update to once
# system/signers exists. Run it on your own computer: the key never leaves it.
#
#   system/release.sh --key      once: makes your key and writes system/signers
#   system/release.sh [FOLDER]   signs what is in that repo (this one) as today's version
set -euo pipefail
here="$(dirname "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")")"
key="${DRG_KEY:-$HOME/.ssh/drg-release}"
signers="$here/system/signers"
fail() { echo "release: $*" >&2; exit 1; }

if [[ "${1:-}" == --key ]]; then
  if [[ ! -e "$key" ]]; then
    echo "Choose a password for the key: without it, any program of yours could sign."
    (umask 077 && mkdir -p "$(dirname "$key")")
    ssh-keygen -t ed25519 -C drg-release -f "$key"
  fi
  line="drg namespaces=\"git\" $(cut -d' ' -f1,2 "$key.pub")"
  grep -qsxF "$line" "$signers" || echo "$line" >>"$signers"
  echo "Written in system/signers. Commit it, push it and sign the first version with system/release.sh."
  echo "Keep a copy of $key: without it the computers would not take another version by themselves."
  exit 0
fi

repo="${1:-$here}"
[[ -e "$key" && -e "$signers" ]] || fail "there is no key yet: system/release.sh --key"
grep -qF "$(cut -d' ' -f2 "$key.pub")" "$signers" || fail "your key is not in system/signers"
[[ -z "$(git -C "$repo" status --porcelain)" ]] || fail "there are changes without a commit"
git -C "$repo" fetch --quiet --tags origin
[[ "$(git -C "$repo" rev-parse HEAD)" == "$(git -C "$repo" rev-parse '@{upstream}')" ]] || fail "this is not what is on GitHub: pull or push first"

version="v$(date +%Y.%m.%d)" n=1 tag=""
tag="$version"
while git -C "$repo" rev-parse --quiet --verify "refs/tags/$tag" >/dev/null; do tag="$version.$((n++))"; done
git -C "$repo" -c gpg.format=ssh -c gpg.ssh.program=ssh-keygen -c user.signingkey="$key" tag --sign --message "$tag" "$tag"
git -C "$repo" push --quiet origin "refs/tags/$tag"
echo "$tag is out."
