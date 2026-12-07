#!/usr/bin/env bash
# Checks that the ELF files under the given paths need no symbol newer than Ubuntu 22.04 provides
# (glibc 2.35, libstdc++ GLIBCXX_3.4.30, CXXABI_1.3.13). A Linux bundle or AppImage must start on
# Ubuntu 22.04 and on everything newer. Exits 1 and names each file and symbol version that is too new.
#
# Usage: tools/check-linux-glibc-baseline.sh PATH...   (a file, or a folder searched recursively)
# Needs: objdump (binutils). Not run on macOS or Windows.

set -u

max_glibc=2.35
max_glibcxx=3.4.30
max_cxxabi=1.3.13

if [ $# -eq 0 ]; then
    echo "usage: check-linux-glibc-baseline.sh PATH..." >&2
    exit 2
fi
command -v objdump >/dev/null || { echo "objdump is needed (binutils)" >&2; exit 2; }

# True (0) when version $1 is newer than limit $2 (dotted numbers).
newer() {
    [ "$1" != "$2" ] && [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -n 1)" = "$1" ]
}

fails=0
checked=0
files=()
for p in "$@"; do
    if [ -d "$p" ]; then
        while IFS= read -r f; do files+=("$f"); done < <(find "$p" -type f | sort)
    elif [ -f "$p" ]; then
        files+=("$p")
    else
        echo "not found: $p" >&2
        exit 2
    fi
done

for f in ${files[@]+"${files[@]}"}; do
    # Versioned symbols appear as (GLIBC_2.35) in the dynamic symbol table; a file that is not an
    # ELF object makes objdump fail, and it is skipped.
    dynsyms=$(objdump -T "$f" 2>/dev/null) || continue
    checked=$((checked + 1))
    versions=$(grep -o '(\(GLIBC\|GLIBCXX\|CXXABI\)_[0-9.]*)' <<<"$dynsyms" | tr -d '()' | sort -u)
    for v in $versions; do
        case "$v" in
            GLIBC_*) limit=$max_glibc ;;
            GLIBCXX_*) limit=$max_glibcxx ;;
            CXXABI_*) limit=$max_cxxabi ;;
            *) continue ;;
        esac
        if newer "${v#*_}" "$limit"; then
            echo "FAIL: $f needs $v (Ubuntu 22.04 has ${v%%_*}_${limit})"
            fails=$((fails + 1))
        fi
    done
done

if [ "$checked" -eq 0 ]; then
    echo "FAIL: no ELF file under $* (nothing to check)"
    exit 1
fi
if [ "$fails" -eq 0 ]; then
    echo "ok:   $checked ELF file(s) need no symbol newer than GLIBC $max_glibc, GLIBCXX $max_glibcxx, CXXABI $max_cxxabi"
    exit 0
fi
echo "FAILED: $fails symbol version(s) newer than Ubuntu 22.04 provides"
exit 1
