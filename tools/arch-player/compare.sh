#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
#
# compare.sh [PREFIX...]
#
# Arch Player against its mock-ups: captures every registered screen
# (archr-player --list) at 640x480, 720x720 and 1024x768 with fixture data
# (archr-player --capture) and writes target/arch-player-compare/index.html,
# each capture beside docs/arch-player/maquetes/png/<id>-<WxH>.png. A
# mock-up PNG that is missing is rendered with `node build.js <code>` first.
# Codes starting with s40 (Arquivos) take the mock-up from
# docs/arquivos/maquetes/png/<code>-640x480.png (tools/arquivos/render-mockups.sh),
# are also captured at 480x320, and the other sizes read
# "sem maquete: conferir proporção" on the mock-up side.
# PREFIX keeps only the screens whose code starts with it (s07, s08a).
# The approved mock-up is the contract: look at every pair.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "${here}/../.." && pwd)
maquetes=${repo}/docs/arch-player/maquetes
out=${repo}/target/arch-player-compare
sizes=(640x480 720x720 1024x768)
s40_sizes=(640x480 480x320 720x720 1024x768)
arquivos=${repo}/docs/arquivos/maquetes/png

cd "${repo}"
systemd-run --user --scope -q -p MemoryMax=12G \
	cargo build -q -p archr-player --bin archr-player
bin=${CARGO_TARGET_DIR:-${repo}/target}/debug/archr-player

rm -rf "${out}"
mkdir -p "${out}/cap" "${out}/mock"

wanted() {
	local code=$1 p
	[ "${#prefixes[@]}" -eq 0 ] && return 0
	for p in "${prefixes[@]}"; do
		[[ ${code} == "${p}"* ]] && return 0
	done
	return 1
}
prefixes=("$@")

rows=""
count=0
while read -r code slug; do
	wanted "${code}" || continue
	size_list=("${sizes[@]}")
	[[ ${code} == s40* ]] && size_list=("${s40_sizes[@]}")
	for size in "${size_list[@]}"; do
		nomock=0
		if [[ ${code} == s40* ]]; then
			mock=${arquivos}/${code}-${size}.png
			[ "${size}" = 640x480 ] || nomock=1
		else
			mock=${maquetes}/png/${slug}-${size}.png
		fi
		if [ "${nomock}" = 0 ] && [[ ${code} != s40* ]] && [ ! -s "${mock}" ]; then
			(cd "${maquetes}" && node build.js "${code}") >&2 ||
				echo "compare: cannot render the mock-up ${slug} (node build.js)" >&2
		fi
		"${bin}" --capture "${code}" --size "${size}" --out "${out}/cap/${slug}-${size}.png"
		mock_cell="<p class=miss>mock-up missing</p>"
		if [ "${nomock}" = 1 ]; then
			mock_cell="<p class=miss>sem maquete: conferir proporção</p>"
		elif [ -s "${mock}" ]; then
			cp "${mock}" "${out}/mock/${slug}-${size}.png"
			mock_cell="<img src=\"mock/${slug}-${size}.png\" alt=\"mock-up\">"
		fi
		rows+="<section><h2>${slug} · ${size}</h2><div class=pair>"
		rows+="<figure><figcaption>Arch Player</figcaption><img src=\"cap/${slug}-${size}.png\" alt=\"capture\"></figure>"
		rows+="<figure><figcaption>Mock-up</figcaption>${mock_cell}</figure></div></section>"
		count=$((count + 1))
	done
done < <("${bin}" --list)

cat >"${out}/index.html" <<EOF
<!doctype html>
<html lang="pt-BR"><head><meta charset="utf-8"><title>Arch Player × mock-ups</title>
<style>
body{margin:0;padding:16px;background:#101014;color:#eee;font:14px system-ui,sans-serif}
h1{font-size:20px;margin:0 0 12px}
h2{font-size:15px;margin:24px 0 8px;color:#bbb}
.pair{display:flex;gap:16px;flex-wrap:wrap;align-items:flex-start}
figure{margin:0}
figcaption{color:#999;margin-bottom:4px}
img{display:block;max-width:100%;border:1px solid #333}
.miss{color:#f80}
</style></head><body>
<h1>Arch Player × mock-ups (${count} pairs)</h1>
${rows}
</body></html>
EOF
echo "compare: ${count} pairs in ${out}/index.html"
