#!/bin/sh
# RUSTC_WORKSPACE_WRAPPER for `alpine.sh deps`: Cargo compiles every
# dependency as usual, but the workspace's own crates only get empty output
# files. The prebuilt artifact holds dependencies only, so compiling and
# linking the forge-* crates for it would be thrown away (D-318).
#
# Cargo runs the wrapper for workspace crates only, so the dependencies'
# fingerprints are the same as in a release build.
set -eu
rustc=$1; shift

name=""; out=""; extra=""; type=""; emit=""; prev=""
for a in "$@"; do
  case "$prev" in
    --crate-name) name=$a ;;
    --out-dir) out=$a ;;
    --crate-type) type="$type $a" ;;
    -C) case "$a" in extra-filename=*) extra=${a#extra-filename=} ;; esac ;;
  esac
  case "$a" in --emit=*) emit=${a#--emit=} ;; esac
  prev=$a
done

# Version queries and build scripts run for real; the scripts are small and
# Cargo executes them.
if [ -z "$out" ] || [ -z "$emit" ] || [ "$name" = build_script_build ]; then
  exec "$rustc" "$@"
fi

case "$type" in *proc-macro*) exec "$rustc" "$@" ;; esac

echo "$out/$name$extra.d:" > "$out/$name$extra.d"
case "$type" in
  *bin*) : > "$out/$name$extra" ;;
  *) : > "$out/lib$name$extra.rlib"; : > "$out/lib$name$extra.rmeta" ;;
esac
