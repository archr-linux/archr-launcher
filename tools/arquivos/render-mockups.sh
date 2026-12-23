#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
#
# render-mockups.sh
#
# Renders the approved Arquivos mock-ups (docs/arquivos/maquetes/*.dc.html)
# to docs/arquivos/maquetes/png/<code>-640x480.png with headless chromium.
# Exits non-zero if any PNG is missing or smaller than 5 KB.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "${here}/../.." && pwd)
maquetes=${repo}/docs/arquivos/maquetes
png=${maquetes}/png
chrome=${CHROMIUM:-chromium}

# code:file
map=(
	s40a:paineis
	s40b:atalhos
	s40c:acoes
	s40d:acoes
	s40e:colar
	s40f:conflito
	s40g:apagar
	s40h:editor
	s40i:permissoes
	s40j:lixeira
)

mkdir -p "${png}"
fail=0
for pair in "${map[@]}"; do
	code=${pair%%:*}
	file=${maquetes}/Arquivos-${pair#*:}.dc.html
	out=${png}/${code}-640x480.png
	rm -f "${out}"
	"${chrome}" --headless=new --disable-gpu --hide-scrollbars \
		--window-size=640,480 --virtual-time-budget=5000 \
		--screenshot="${out}" "file://${file}" >/dev/null 2>&1 || true
	size=$(stat -c %s "${out}" 2>/dev/null || echo 0)
	if [ "${size}" -lt 5120 ]; then
		echo "render-mockups: ${out} missing or under 5 KB (${size} bytes)" >&2
		fail=1
	fi
done
exit "${fail}"
