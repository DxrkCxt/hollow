#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
set -eu

if [ "$#" -ne 3 ]; then
    printf 'Usage: %s DIST_DIR RELEASE_TAG OUTPUT_JAR\n' "$0" >&2
    exit 2
fi

wrapper=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
staging=$(mktemp -d)
trap 'rm -rf -- "$staging"' EXIT
mkdir -p "$staging/native"

for target in windows-x64.exe linux-x64-musl linux-arm64-musl macos-arm64; do
    cp -- "$1/hollow-$2-$target" "$staging/native/$target"
done
mvn --batch-mode --no-transfer-progress --file "$wrapper/pom.xml" \
    "-Drevision=${2#v}" "-Dhollow.native.dir=$staging/native" \
    "-Dhollow.build.dir=$staging/build" -Dmaven.test.skip=true package
cp -- "$staging/build/hollow-java-wrapper.jar" "$3"
