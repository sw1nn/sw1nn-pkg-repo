default:
    @just --list

# Refuse to release from any branch other than main.
_assert-main:
    #!/usr/bin/env bash
    set -euo pipefail
    branch=$(git branch --show-current)
    if [ "$branch" != "main" ]; then
        echo "ERROR: releases can only be run from main (currently on '$branch')" >&2
        exit 1
    fi

# Refuse to release unless every commit since the last tag has a good signature.
_assert-signed:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! tag=$(git describe --tags --abbrev=0 --match 'v*' 2>/dev/null); then
        echo "ERROR: no release tag found to check the released commits against" >&2
        exit 1
    fi
    bad=$(git log --format='%G? %h %s' "$tag..HEAD" | grep -Ev '^[GU] ' || true)
    if [ -n "$bad" ]; then
        echo "ERROR: every commit since $tag must be signed with a good signature" >&2
        echo "  G good, U good (untrusted key), B bad, N unsigned, E cannot check" >&2
        echo "$bad" >&2
        exit 1
    fi

# Bump the version, tag, run the release hooks (see cog.toml), then package.
release type='auto': _assert-main _assert-signed && package
    cog bump --{{type}}

# Build the Arch packages in a clean chroot and upload the current version.
package:
    #!/usr/bin/env bash
    set -euo pipefail
    pkgver=$(sed -n 's/^pkgver=//p' packaging/arch/PKGBUILD)
    sw1nn-makepkg-chroot -C packaging/arch
    sw1nn-pkg-ctl upload --wait-for-indexed packaging/arch/*-"$pkgver"-*.pkg.tar.zst
