#!/usr/bin/env bash
# Generates the library scan fixtures: synthetic tones, noise and test
# patterns only (no real music). Each file is at least 50 KB (MIN_BYTES)
# and kept small otherwise. Needs ffmpeg (libmp3lame, libvorbis, libopus,
# aac, flac, libx264). Run from anywhere; writes next to this script.
set -euo pipefail
cd "$(dirname "$0")"

ff() { ffmpeg -hide_banner -loglevel error -y "$@"; }
# Noise does not compress, so a few seconds reach 50 KB at low rates.
noise=(-f lavfi -i "anoisesrc=d=8:c=pink:r=22050:a=0.2:s=1")
tags=(-metadata title="Fixture Title" -metadata artist="Fixture Artist"
      -metadata album="Fixture Album" -metadata track=3)

# A tiny synthetic cover (test pattern), embedded in the ID3v2.3 MP3 and
# the FLAC so the picture probe has something to find.
ff -f lavfi -i "testsrc=s=32x32:d=1" -frames:v 1 cover.tmp.png
# MP3 with an ID3v2.3 tag and a picture (APIC).
ff "${noise[@]}" -i cover.tmp.png -map 0:a -map 1:v -c:v copy -disposition:v attached_pic -ac 1 -c:a libmp3lame -b:a 64k -id3v2_version 3 -write_id3v1 0 \
   -metadata title="V23 Title" -metadata artist="V23 Artist" \
   -metadata album="V23 Album" -metadata track=1 id3v23.mp3
# MP3 with only an ID3v1 tag (F034).
# ffmpeg writes no ID3v1 once ID3v2 is off, so the 128-byte block is
# appended here: TAG, title/artist/album (30 each), year (4), comment (28),
# a zero byte, the track (ID3v1.1) and genre 255 (none).
ff "${noise[@]}" -ac 1 -c:a libmp3lame -b:a 64k -id3v2_version 0 -write_id3v1 0 \
   -map_metadata -1 id3v1.mp3
pad() { printf '%s' "$1"; head -c $(($2 - ${#1})) /dev/zero; }
{ printf 'TAG'; pad "V1 Title" 30; pad "V1 Artist" 30; pad "V1 Album" 30
  pad "2026" 4; pad "" 28; printf '\000\007\377'; } >> id3v1.mp3
ff -f lavfi -i "anoisesrc=d=2:c=pink:r=22050:a=0.2:s=1" -i cover.tmp.png \
   -map 0:a -map 1:v -c:v copy -disposition:v attached_pic -ac 1 -sample_fmt s16 \
   -c:a flac "${tags[@]}" tagged.flac
# M4A with a cover atom (covr), for the embedded cover reader (F034); in
# its own folder so the scan tests keep their file counts.
mkdir -p covers
ff "${noise[@]}" -i cover.tmp.png -map 0:a -map 1:v -c:v copy -disposition:v attached_pic \
   -ac 1 -c:a aac -b:a 64k "${tags[@]}" covers/cover.m4a
rm -f cover.tmp.png
ff "${noise[@]}" -ac 1 -c:a libvorbis -b:a 64k "${tags[@]}" tagged.ogg
ff "${noise[@]}" -ac 1 -c:a aac -b:a 64k "${tags[@]}" tagged.m4a
ff "${noise[@]}" -ac 1 -c:a libopus -b:a 64k "${tags[@]}" tagged.opus
ff -f lavfi -i "sine=f=440:d=1.3:r=22050" -ac 1 -c:a pcm_s16le "${tags[@]}" tagged.wav
# Videos: a test pattern with noise so the encoder cannot shrink it below 50 KB.
vid=(-f lavfi -i "testsrc=s=160x120:r=15:d=4,noise=alls=40:allf=t:all_seed=1")
ff "${vid[@]}" -c:v libx264 -preset veryfast -b:v 150k -pix_fmt yuv420p \
   -metadata title="Video Title" clip.mp4
ff "${vid[@]}" -c:v libx264 -preset veryfast -b:v 150k -pix_fmt yuv420p clip.mkv

for f in *.mp3 *.flac *.ogg *.m4a *.opus *.wav *.mp4 *.mkv; do
  size=$(stat -c %s "$f")
  if [ "$size" -lt 51200 ]; then echo "$f is $size bytes, below 50 KB" >&2; exit 1; fi
done
ls -l
