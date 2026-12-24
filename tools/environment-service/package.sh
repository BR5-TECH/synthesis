#!/bin/sh
# Make the package of the environment service for one host.
#
# Specification: specifications/infra/RNB-remote-service-build.md
#
# Usage: package.sh <program> <target> <output folder>
#
# <target> is linux-x86_64, linux-aarch64, macos-x86_64, or macos-aarch64. The
# package holds the program, the ONNX Runtime library (RNB-FR-ONNX), and the
# Microsandbox runtime (RNB-FR-SBOX). Neither is released for macos-x86_64, so
# its package holds the program alone.

set -eu

program=${1:?usage: package.sh <program> <target> <output folder>}
target=${2:?usage: package.sh <program> <target> <output folder>}
output=${3:?usage: package.sh <program> <target> <output folder>}

# The version that `ort` in src-tauri/Cargo.toml is made for (api-24).
onnx_version=1.24.4
# The version of the `microsandbox` crate in src-tauri/Cargo.toml.
sandbox_version=0.7.8
onnx=
case "$target" in
  linux-x86_64)
    onnx=linux-x64
    onnx_sum=3a211fbea252c1e66290658f1b735b772056149f28321e71c308942cdb54b747
    library=libonnxruntime.so
    sandbox=linux-x86_64
    sandbox_sum=86f9f72dc3e639c7175bc07909b4b63ce412517c1ef8a2e1921171af5682fded
    ;;
  linux-aarch64)
    onnx=linux-aarch64
    onnx_sum=866109a9248d057671a039b9d725be4bd86888e3754140e6701ec621be9d4d7e
    library=libonnxruntime.so
    sandbox=linux-aarch64
    sandbox_sum=6a9905fe80a7e4e3ff554896ef733a3cc6ed653924135631c28dece65a011cfd
    ;;
  macos-aarch64)
    onnx=osx-arm64
    onnx_sum=93787795f47e1eee369182e43ed51b9e5da0878ab0346aecf4258979b8bba989
    library=libonnxruntime.dylib
    sandbox=darwin-aarch64
    sandbox_sum=5dbe0d921c6b6f807d2c59f87e0a3c3a648424871b6bee513b837a8c600a2493
    ;;
  macos-x86_64) ;;
  *)
    echo "package: \"$target\" is no host of the service" >&2
    exit 2
    ;;
esac

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d ' ' -f 1
  else
    shasum -a 256 "$1" | cut -d ' ' -f 1
  fi
}

part=$(mktemp -d)
trap 'rm -rf "$part"' EXIT
mkdir -p "$output/.cache" "$part/package"
output=$(cd "$output" && pwd)

# fetch <url> <sum>: print the path of the archive. A kept one is used only where
# its sum agrees.
fetch() {
  kept="$output/.cache/$(basename "$1")"
  if [ ! -f "$kept" ] || [ "$(sha256 "$kept")" != "$2" ]; then
    curl --fail --location --silent --show-error --retry 5 --output "$kept" "$1"
  fi
  if [ "$(sha256 "$kept")" != "$2" ]; then
    echo "package: \"$1\" does not agree with its checksum" >&2
    rm -f "$kept"
    exit 1
  fi
  echo "$kept"
}

cp "$program" "$part/package/synthesis-host"
chmod 755 "$part/package/synthesis-host"

if [ -n "$onnx" ]; then
  release=onnxruntime-$onnx-$onnx_version
  archive=$(fetch "https://github.com/microsoft/onnxruntime/releases/download/v$onnx_version/$release.tgz" "$onnx_sum")
  tar xzf "$archive" -C "$part"
  # The name can be a link to a file with the version. The package has the file.
  cp -L "$part/$release/lib/$library" "$part/package/$library"
  cp "$part/$release/LICENSE" "$part/package/LICENSE-onnxruntime"
  archive=$(fetch "https://github.com/superradcompany/microsandbox/releases/download/v$sandbox_version/microsandbox-$sandbox.tar.gz" "$sandbox_sum")
  cp "$archive" "$part/package/microsandbox-runtime.tar.gz"
fi

name=synthesis-host-$target.tar.gz
tar czf "$output/$name" -C "$part/package" .
(cd "$output" && echo "$(sha256 "$name")  $name" >"$name.sha256")
echo "package: $output/$name"
