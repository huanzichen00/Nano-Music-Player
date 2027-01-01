#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
case "${1:-}" in
  --debug) profile=debug ;;
  "") profile=release ;;
  *) echo 'Usage: scripts/build-netease.sh [--debug]' >&2; exit 1 ;;
esac
cd "$root/tools/netease"
dest="$root/target/$profile"
mkdir -p "$dest"
go build -mod=readonly -trimpath -ldflags="-s -w" -o "$dest/nano-netease$(go env GOEXE)" .
# Include only the modules linked into the helper.
go list -mod=readonly -deps -f '{{if .Module}}{{if not .Module.Main}}{{with .Module}}{{if .Replace}}{{.Replace.Path}} {{.Replace.Version}} {{else}}{{.Path}} {{.Version}} {{end}}{{.Dir}}{{end}}{{end}}{{end}}' . > "$dest/netease-modules"
{
    cat "$(go env GOROOT)/LICENSE"
    sort -u "$dest/netease-modules" | while read -r name version dir; do
        [ -n "$name" ] || continue
        printf '\n\n%s %s\n\n' "$name" "$version"
        if [ -f "$dir/LICENSE.md" ]; then cat "$dir/LICENSE.md"; else cat "$dir/LICENSE"; fi
    done
} > "$dest/netease-licenses.txt"
rm "$dest/netease-modules"
