#!/bin/sh
# The linkage check of the Linux program of the environment service.
#
# Specification: specifications/infra/RNB-remote-service-build.md RNB-FR-LINK
#
# Usage: check-linkage.sh <program>
#
# It reads the libraries that the program needs and the newest version of the C
# library that a symbol asks for. Another library, or a newer version, fails.

set -eu
export LC_ALL=C

most_glibc=2.35
program=${1:?usage: check-linkage.sh <program>}

needed=$(readelf -d "$program" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p')
if [ -z "$needed" ]; then
  echo "check-linkage: no library was read from \"$program\"" >&2
  exit 1
fi
failed=0
for library in $needed; do
  case "$library" in
    libc.so.6 | libm.so.6 | libgcc_s.so.1 | ld-linux-x86-64.so.2 | ld-linux-aarch64.so.1) ;;
    *)
      echo "check-linkage: the program needs \"$library\", which a server can lack" >&2
      failed=1
      ;;
  esac
done
newest=$(readelf -V "$program" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -V | tail -n 1)
if [ "$(printf '%s\n%s\n' "$most_glibc" "$newest" | sort -V | tail -n 1)" != "$most_glibc" ]; then
  echo "check-linkage: the program needs glibc $newest, and $most_glibc is the limit" >&2
  failed=1
fi
[ "$failed" = 0 ] && echo "check-linkage: ok, glibc $newest"
exit "$failed"
